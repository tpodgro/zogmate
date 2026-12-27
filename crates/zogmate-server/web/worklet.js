// Découpe le micro en trames de 20 ms (960 échantillons à 48 kHz).
class ZogCapture extends AudioWorkletProcessor {
  constructor() {
    super();
    this.buf = new Float32Array(960);
    this.fill = 0;
    this.gain = this.goal = 1; // volume donné au micro
    this.trim = 1; // ce que le limiteur retire
    this.port.onmessage = (e) => { this.goal = e.data; };
  }
  process(inputs) {
    const ch = inputs[0] && inputs[0][0];
    if (!ch) return true;
    let i = 0;
    while (i < ch.length) {
      const n = Math.min(ch.length - i, 960 - this.fill);
      this.buf.set(ch.subarray(i, i + n), this.fill);
      this.fill += n;
      i += n;
      if (this.fill === 960) {
        // Le niveau se mesure avant le volume : le changer ne change pas ce qui ouvre le micro.
        let sum = 0, peak = 0;
        for (let k = 0; k < 960; k++) sum += this.buf[k] * this.buf[k];
        const step = (this.goal - this.gain) / 960;
        for (let k = 0; k < 960; k++) { this.buf[k] *= this.gain + step * (k + 1); peak = Math.max(peak, Math.abs(this.buf[k])); }
        this.gain = this.goal;
        // Un éclat de voix ne sature pas : la trame baisse d'un coup, puis remonte doucement.
        const need = peak > 0.95 ? 0.95 / peak : 1, from = Math.min(this.trim, need);
        const to = Math.min(need, from + 0.02);
        if (from < 1 || to < 1) for (let k = 0; k < 960; k++) this.buf[k] *= from + (to - from) * (k / 960);
        this.trim = to;
        const frame = this.buf.slice();
        this.port.postMessage({ frame, rms: Math.sqrt(sum / 960) }, [frame.buffer]);
        this.fill = 0;
      }
    }
    return true;
  }
}
registerProcessor('zog-capture', ZogCapture);

// Le son d'un partage : les deux côtés, l'un après l'autre dans chaque trame.
class ZogShare extends AudioWorkletProcessor {
  constructor() { super(); this.buf = new Float32Array(1920); this.fill = 0; }
  process(inputs) {
    const [left, right = left] = inputs[0] || [];
    if (!left) return true;
    for (let i = 0; i < left.length; i++) {
      this.buf[this.fill] = left[i];
      this.buf[960 + this.fill] = right[i];
      if (++this.fill < 960) continue;
      let sum = 0;
      for (const v of this.buf) sum += v * v;
      const frame = this.buf.slice();
      this.port.postMessage({ frame, rms: Math.sqrt(sum / 1920) }, [frame.buffer]);
      this.fill = 0;
    }
    return true;
  }
}
registerProcessor('zog-share', ZogShare);

// Lecture de la voix d'une personne. Les trames décodées s'empilent ici ; on
// garde un peu d'avance, et davantage quand la connexion est irrégulière. S'il
// n'y a plus rien à jouer, le son s'éteint en douceur au lieu de claquer.
// Avant cela, sa voix est amenée peu à peu au même volume que les autres :
// la correction suit la moyenne de plusieurs secondes de parole, pas chaque
// mot. Même chose que `Leveler` dans l'application (`dsp.rs`).
class Leveler {
  constructor() { this.speech = -26; this.heard = 15; this.db = 0; this.trim = 1; }
  process(f, even) {
    let sum = 0;
    for (const v of f) sum += v * v;
    const level = 10 * Math.log10(Math.max(sum / f.length, 1e-10));
    if (level > -52) {
      const weight = level > this.speech - 12 ? 1 : 0.1;
      this.heard = Math.min(300, this.heard + weight);
      this.speech += (level - this.speech) * weight / this.heard;
    }
    const goal = even ? Math.max(-20, Math.min(12, -26 - this.speech)) : 0;
    const from = 10 ** (this.db / 20);
    this.db += Math.max(-0.3, Math.min(0.3, goal - this.db));
    const step = (10 ** (this.db / 20) - from) / f.length;
    for (let k = 0; k < f.length; k++) {
      let v = f[k] * (from + step * (k + 1));
      if (even) {
        // Un éclat de voix ne dépasse pas ce niveau.
        this.trim += (1 - this.trim) * 0.0002;
        const top = Math.abs(v);
        if (top * this.trim > 0.8) this.trim = 0.8 / top;
        v *= this.trim;
      }
      f[k] = v;
    }
  }
}

const FADE = 240; // 5 ms
const LEAD_MIN = 1920, LEAD_MAX = 9600; // 40 à 200 ms
class ZogPlay extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const { voice, even, sides = 1 } = options.processorOptions || {};
    this.sides = sides; // chaque trame les contient l'un après l'autre
    this.leveler = voice ? new Leveler() : null;
    this.even = even;
    this.queue = [];
    this.off = 0;     // position dans la première trame
    this.held = 0;    // échantillons en attente
    this.lead = 2880; // avance voulue avant de commencer (60 ms)
    this.playing = false;
    this.gain = 0;
    this.last = [0, 0]; // dernier échantillon joué de chaque côté, prolongé pendant le fondu
    this.ended = false;
    this.calm = 0;
    this.skip = false;
    this.closed = false;
    this.wait = this.extra = 0; // la voix attend la fin d'un son, et l'avance que ça donne
    this.port.onmessage = (e) => {
      if (e.data === 'end') { this.ended = true; return; }
      if (e.data === 'close') { this.closed = true; return; }
      if (typeof e.data === 'boolean') { this.even = e.data; return; }
      if (e.data.hold) { this.wait = this.extra = e.data.hold; return; }
      this.ended = false;
      if (this.leveler) this.leveler.process(e.data, this.even);
      this.queue.push(e.data);
      this.held += e.data.length / this.sides;
      // Trop de retard accumulé : on saute ce qui dépasse, sous un fondu.
      if (this.held > this.lead + this.extra + 14400) this.skip = true;
    };
  }
  next() {
    const f = this.queue[0], n = f.length / this.sides;
    for (let c = 0; c < this.sides; c++) this.last[c] = f[c * n + this.off];
    this.off++;
    this.held--;
    if (this.off === n) { this.queue.shift(); this.off = 0; }
  }
  process(_, outputs) {
    const out = outputs[0];
    const put = (i) => { for (let c = 0; c < out.length; c++) out[c][i] = this.last[c] * this.gain; };
    for (let i = 0; i < out[0].length; i++) {
      const waits = this.wait > 0;
      if (waits) this.wait--;
      if (!this.playing && !waits && this.held && (this.held >= this.lead || this.ended)) this.playing = true;
      if (this.playing && this.held && !this.skip && !waits) {
        // Fin de la prise de parole : on baisse avant le dernier échantillon.
        const step = this.ended && this.held <= FADE ? -1 : 1;
        this.gain = Math.max(0, Math.min(1, this.gain + step / FADE));
        this.next();
        put(i);
        // Une longue période sans accroc : on réduit peu à peu l'avance.
        if (++this.calm > 480000) { this.calm = 0; this.lead = Math.max(LEAD_MIN, this.lead - 480); }
      } else if (this.playing) {
        // Plus rien à jouer, ou un saut à faire : fondu, puis on refait de l'avance.
        this.gain = Math.max(0, this.gain - 1 / FADE);
        if (this.skip && this.held) this.next();
        put(i);
        if (this.gain === 0) {
          if (this.skip) {
            while (this.held > this.lead) this.next();
            this.skip = false;
          } else {
            this.playing = false;
            if (!waits) this.extra = 0;
            if (!this.ended && !waits) this.lead = Math.min(LEAD_MAX, this.lead + 960);
          }
          this.calm = 0;
          this.last.fill(0);
        }
      }
    }
    return !this.closed;
  }
}
registerProcessor('zog-play', ZogPlay);
