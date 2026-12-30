#!/usr/bin/env python3
"""Fabrique les voix qui annoncent les évènements, avec Pocket TTS (Kyutai).

  pip install pocket-tts==4.0.1 soundfile scipy faster-whisper   (et ffmpeg)
  tools/gen-voix.py dire <dossier> [voix…]      dit chaque phrase plusieurs fois
  tools/gen-voix.py choisir <dossier> [voix…]   garde la prise la mieux comprise

Pour ajouter des phrases sans refaire les autres : les mettre à la fin de PHRASES
et lancer `dire <dossier vide> --depuis=<place de la première>`. `choisir` reprend
dans l'enregistrement actuel les phrases qui n'ont aucune prise.

Tout se calcule sur le PC. Une phrase de deux mots est parfois mal dite : on en
fait plusieurs prises, une reconnaissance vocale les écoute, et la meilleure va
dans assets/voix/<voix>-<langue>.mp3. Une phrase toutes les SLOT secondes, dans
l'ordre de PHRASES : le même que dans `voices.rs` et `app.js`.

Chaque voix parle seulement sa langue maternelle. Certaines sont dans Pocket TTS,
les autres partent d'un enregistrement du catalogue de Kyutai : il faut alors
avoir accepté les conditions de https://huggingface.co/kyutai/pocket-tts et être
connecté à Hugging Face.

N'utiliser que des voix dont la licence permet la distribution : ni Cosette ni
Jean (usage non commercial). Pour celle d'une personne qu'on connaît, il faut son
accord. Une voix ajoutée ici s'ajoute aussi à `voices.rs`,
à `VOICES` dans `app.js`, et au README.
"""
import os, re, subprocess, sys, unicodedata
from pathlib import Path

SLOT, TAKES = 2.0, 12
CATALOGUE = "hf://kyutai/tts-voices/"
# Les voix du club partent d'extraits qui ne sont pas publiés : <VOIX_CLUB>/<voix>.wav.
# Bruno n'y est pas : ce sont ses vraies phrases, enregistrées au micro.
CLUB = os.environ.get("VOIX_CLUB")
VOICES = {
    "robin": ("fr", CATALOGUE + "cml-tts/fr/4482_3103_000063-0001_enhanced.wav"),
    "sacha": ("fr", CATALOGUE + "cml-tts/fr/928_486_000075-0001_enhanced.wav"),
    "estelle": ("fr", "estelle"),
    "camille": ("fr", CATALOGUE + "cml-tts/fr/12080_11650_000047-0001_enhanced.wav"),
    "louise": ("fr", CATALOGUE + "cml-tts/fr/1591_1028_000108-0004_enhanced.wav"),
    "manon": ("fr", CATALOGUE + "cml-tts/fr/2154_2576_000020-0003_enhanced.wav"),
    "juliette": ("fr", CATALOGUE + "cml-tts/fr/577_394_000070-0001_enhanced.wav"),
    "charlie": ("fr", CATALOGUE + "cml-tts/fr/8128_7016_000047-0002_enhanced.wav"),
    **{v: ("fr", f"{CLUB}/{v}.wav") for v in ["yass", "momo", "toma", "lucas", "karim", "ludo"] if CLUB},
    "anna": ("en", "anna"),
    "vera": ("en", "vera"),
    "paul": ("en", "paul"),
    "stuart_bell": ("en", "stuart_bell"),
    "peter_yearsley": ("en", "peter_yearsley"),
    "alba": ("en", "alba"),
    "eponine": ("en", "eponine"),
    "fantine": ("en", "fantine"),
    "jane": ("en", "jane"),
    "george": ("en", "george"),
    "michael": ("en", "michael"),
    "alex": ("en", CATALOGUE + "unmute-prod-website/developer-1.mp3"),
}
# Une virgule sépare deux mots qu'il ne faut pas lier : sans elle, « son activé »
# se dit « son nactivé ». La pause est ensuite ramenée à PAUSE secondes.
PAUSE = 0.08
PHRASES = {
    "fr": ["Connecté.", "Déconnecté.", "Quelqu'un arrive.", "Quelqu'un est parti.", "Canal changé.",
           "Micro coupé.", "Micro activé.", "Son coupé.", "Son, activé.", "Partage d'écran.",
           "Un ami est en ligne.", "Un ami est hors ligne.", "Quelqu'un est en ligne.", "Quelqu'un est hors ligne.",
           "Partage terminé.", "Connexion perdue.", "Connexion rétablie.", "Demande d'ami.", "Demande acceptée.",
           "Tu as été expulsé.", "Appel terminé.", "Appel manqué.", "Micro bloqué.", "Micro débloqué.",
           "Nouvelle partie.", "À toi de jouer.", "À toi de dessiner.", "Mot trouvé.", "Partie terminée.",
           "Nouveau message.", "Message privé.", "On t'a mentionné.", "On t'a envoyé un poke.", "Appel entrant.",
           "En direct sur Twitch.", "Ça n'a pas marché.", "Chuchotement impossible."],
    "en": ["Connected.", "Disconnected.", "Someone joined.", "Someone left.", "Channel switched.",
           "Microphone muted.", "Microphone activated.", "Sound muted.", "Sound resumed.", "Screen sharing started.",
           "A friend is online.", "A friend is offline.", "Someone is online.", "Someone is offline.",
           "Screen sharing stopped.", "Connection lost.", "Connection restored.", "Friend request.", "Request accepted.",
           "You were kicked.", "Call ended.", "Missed call.", "Microphone blocked.", "Microphone unblocked.",
           "New game.", "Your turn.", "Your turn to draw.", "Word found.", "Game over.",
           "New message.", "Private message.", "You were mentioned.", "You got a poke.", "Incoming call.",
           "Live on Twitch.", "That did not work.", "Whisper unavailable."],
}
MODELS = {"fr": "french", "en": "english"}
OUT = Path(__file__).resolve().parent.parent / "assets" / "voix"


def say(work, voices, first=0):
    import soundfile, torch
    from pocket_tts import TTSModel
    for lang, phrases in PHRASES.items():
        mine = [v for v in voices if VOICES[v][0] == lang]
        model = TTSModel.load_model(language=MODELS[lang]) if mine else None
        for voice in mine:
            state = model.get_state_for_audio_prompt(VOICES[voice][1])
            for n, text in list(enumerate(phrases))[first:]:
                for take in range(TAKES):
                    path = work / lang / voice / f"{n}_{take}.wav"
                    if path.exists():
                        continue
                    path.parent.mkdir(parents=True, exist_ok=True)
                    torch.manual_seed(1000 * take + 7)
                    soundfile.write(path, model.generate_audio(state, text).numpy(), model.sample_rate)
            print(lang, voice, flush=True)


def heard(text, lang):
    """Ce qu'on entend, sans l'orthographe : « demande d'amis » vaut « demande d'ami »."""
    text = unicodedata.normalize("NFD", text.lower())
    words = re.findall(r"[a-z]+", "".join(c for c in text if not unicodedata.combining(c)))
    if lang == "fr":
        same = {"sont": "son", "sons": "son", "amis": "ami"} | dict.fromkeys(["poque", "poques", "pokes", "poc", "pok", "pock"], "poke")
        words = [same[w] if w in same else re.sub(r"(ees|ee|es|er|ez|e)$", "e", w) for w in words]
    # « got a » et « gotta » se prononcent pareil.
    return "".join(words).replace("gotta", "gota")


def clean(audio, rate):
    """Coupe les silences et amène chaque phrase au même volume."""
    import numpy as np
    audio = audio - audio.mean()
    n = rate // 100
    level = np.sqrt(np.convolve(audio**2, np.ones(n) / n, "same"))
    on = np.where(level > level.max() * 0.02)[0]
    cut = slice(max(0, on[0] - rate // 50), on[-1] + rate * 7 // 100)
    audio, level = audio[cut], level[cut]
    audio = audio * 0.1 / np.sqrt((audio[level > level.max() * 0.1] ** 2).mean())
    audio = audio * min(1, 0.7 / np.abs(audio).max())
    up, down = rate * 8 // 1000, rate // 20
    audio[:up] *= np.linspace(0, 1, up)
    audio[-down:] *= np.linspace(1, 0, down)
    return audio


def tighten(audio, rate):
    """Raccourcit la pause de la virgule. Rien si les deux mots sont restés liés."""
    import numpy as np
    n = rate // 100
    level = np.sqrt(np.convolve(audio**2, np.ones(n) / n, "same"))
    loud = np.where(level > level.max() * 0.05)[0]
    gaps = [(a, b) for a, b in zip(loud, loud[1:]) if b - a >= 0.04 * rate]
    # La pause, puis le « c » de « activé », qui coupe aussi le son un instant.
    pause = next((i for i, (a, b) in enumerate(gaps) if b - a >= 0.06 * rate), None)
    if pause is None or pause + 1 == len(gaps):
        return None
    a, b = gaps[pause]
    extra = max(0, b - a - int(PAUSE * rate))
    middle = (a + b - extra) // 2
    return np.concatenate([audio[:middle], audio[middle + extra:]])


def current(voice, lang, n, rate):
    """La phrase n de l'enregistrement actuel, avec le silence qui la suit."""
    import numpy as np
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", OUT / f"{voice}-{lang}.mp3", "-ac", "1", "-ar", str(rate),
                          "-f", "f32le", "-"], check=True, capture_output=True).stdout
    said = np.frombuffer(raw, "float32")[int(n * SLOT * rate):int((n + 1) * SLOT * rate)]
    return said if np.abs(said).max(initial=0) > 0.01 else None


def choose(work, voices):
    import numpy as np, soundfile
    from faster_whisper import WhisperModel
    from scipy.signal import resample_poly
    model = WhisperModel("large-v3")
    OUT.mkdir(parents=True, exist_ok=True)
    for voice in voices:
        for lang in [VOICES[voice][0]]:
            phrases, track = PHRASES[lang], None
            for n, text in enumerate(phrases):
                good, takes = [], sorted((work / lang / voice).glob(f"{n}_*.wav"))
                if not takes:
                    rate = soundfile.info(next((work / lang / voice).glob("*.wav"))).samplerate
                    if (kept := current(voice, lang, n, rate)) is None:
                        sys.exit(f"{voice} ({lang}) : aucune prise de « {text} »")
                    if track is None:
                        track = np.zeros(int(SLOT * rate * len(phrases)))
                    start = int(n * SLOT * rate)
                    track[start:start + len(kept)] = kept
                    continue
                for path in takes:
                    audio, rate = soundfile.read(path)
                    said = clean(audio, rate)
                    if "," in text and (audio := (said := tighten(said, rate))) is None:
                        continue
                    padded = np.pad(resample_poly(audio, 16000, rate), (4000, 8000)).astype("float32")
                    parts = list(model.transcribe(padded, language=lang, beam_size=1, temperature=0,
                                                  condition_on_previous_text=False, without_timestamps=True)[0])
                    if heard(" ".join(p.text for p in parts), lang) == heard(text, lang):
                        good.append((np.mean([p.avg_logprob for p in parts]), said))
                if not good:
                    sys.exit(f"{voice} ({lang}) : aucune prise comprise pour « {text} »")
                usual = np.median([len(a) for _, a in good])
                best = max(good, key=lambda g: g[0] - 0.5 * abs(len(g[1]) - usual) / usual)[1]
                if track is None:
                    track = np.zeros(int(SLOT * rate * len(phrases)))
                # Un peu d'avance : un lecteur peut décaler un MP3 de quelques millisecondes.
                start = int((n * SLOT + 0.06) * rate)
                if len(best) > (SLOT - 0.12) * rate:
                    sys.exit(f"{voice} ({lang}) : « {text} » est trop long")
                track[start:start + len(best)] = best
            wav, mp3 = work / f"{voice}-{lang}.wav", OUT / f"{voice}-{lang}.mp3"
            soundfile.write(wav, track, rate)
            subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libmp3lame", "-q:a", "7",
                            "-map_metadata", "-1", "-id3v2_version", "0", mp3], check=True)
            print(mp3.name, os.path.getsize(mp3) // 1024, "Ko", flush=True)


if len(sys.argv) < 3 or sys.argv[1] not in ("dire", "choisir"):
    sys.exit(__doc__)
since = [int(a.split("=")[1]) for a in sys.argv[3:] if a.startswith("--depuis=")]
names = [a for a in sys.argv[3:] if not a.startswith("--")] or list(VOICES)
if sys.argv[1] == "dire":
    say(Path(sys.argv[2]), names, *since)
else:
    choose(Path(sys.argv[2]), names)
