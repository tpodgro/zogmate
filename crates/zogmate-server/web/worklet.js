// Découpe le micro en trames de 20 ms (960 échantillons à 48 kHz).
class ZogCapture extends AudioWorkletProcessor {
  constructor() {
    super();
    this.buf = new Float32Array(960);
    this.fill = 0;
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
        let sum = 0;
        for (let k = 0; k < 960; k++) sum += this.buf[k] * this.buf[k];
        const frame = this.buf.slice();
        this.port.postMessage({ frame, rms: Math.sqrt(sum / 960) }, [frame.buffer]);
        this.fill = 0;
      }
    }
    return true;
  }
}
registerProcessor('zog-capture', ZogCapture);
