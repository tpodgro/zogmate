#!/usr/bin/env python3
"""Fabrique les voix qui annoncent les évènements, avec Pocket TTS (Kyutai).

  pip install pocket-tts==4.0.1 soundfile scipy faster-whisper   (et ffmpeg)
  tools/gen-voix.py dire <dossier> [voix…]      dit chaque phrase plusieurs fois
  tools/gen-voix.py choisir <dossier> [voix…]   garde la prise la mieux comprise

Tout se calcule sur le PC. Une phrase de deux mots est parfois mal dite : on en
fait plusieurs prises, une reconnaissance vocale les écoute, et la meilleure va
dans assets/voix/<voix>-<langue>.mp3. Une phrase toutes les SLOT secondes, dans
l'ordre de PHRASES : le même que dans `voices.rs` et `app.js`.

N'utiliser que des voix dont la licence permet la distribution : ni Cosette ni
Jean (usage non commercial). Une voix ajoutée ici s'ajoute aussi à `voices.rs`,
à `VOICES` dans `app.js`, et au README.
"""
import os, re, subprocess, sys, unicodedata
from pathlib import Path

SLOT, TAKES = 2.0, 12
VOICES = ["estelle", "anna", "vera", "paul", "stuart_bell", "peter_yearsley"]
PHRASES = {
    "fr": ["Connecté.", "Déconnecté.", "Quelqu'un arrive.", "Quelqu'un est parti.", "Canal changé.",
           "Micro coupé.", "Micro activé.", "Son coupé.", "Son activé.", "Partage d'écran."],
    "en": ["Connected.", "Disconnected.", "Someone joined.", "Someone left.", "Channel switched.",
           "Microphone muted.", "Microphone activated.", "Sound muted.", "Sound resumed.", "Screen sharing started."],
}
MODELS = {"fr": "french", "en": "english"}
OUT = Path(__file__).resolve().parent.parent / "assets" / "voix"


def say(work, voices):
    import soundfile, torch
    from pocket_tts import TTSModel
    for lang, phrases in PHRASES.items():
        model = TTSModel.load_model(language=MODELS[lang])
        for voice in voices:
            state = model.get_state_for_audio_prompt(voice)
            for n, text in enumerate(phrases):
                for take in range(TAKES):
                    path = work / lang / voice / f"{n}_{take}.wav"
                    if path.exists():
                        continue
                    path.parent.mkdir(parents=True, exist_ok=True)
                    torch.manual_seed(1000 * take + 7)
                    soundfile.write(path, model.generate_audio(state, text).numpy(), model.sample_rate)
            print(lang, voice, flush=True)


def heard(text, lang):
    """Ce qu'on entend, sans l'orthographe : « sont activés » vaut « son activé »."""
    text = unicodedata.normalize("NFD", text.lower())
    words = re.findall(r"[a-z]+", "".join(c for c in text if not unicodedata.combining(c)))
    if lang == "fr":
        words = ["son" if w == "sont" else re.sub(r"(ees|ee|es|er|ez|e)$", "e", w) for w in words]
    return "".join(words)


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


def choose(work, voices):
    import numpy as np, soundfile
    from faster_whisper import WhisperModel
    from scipy.signal import resample_poly
    model = WhisperModel("large-v3")
    OUT.mkdir(parents=True, exist_ok=True)
    for voice in voices:
        for lang, phrases in PHRASES.items():
            track = None
            for n, text in enumerate(phrases):
                good = []
                for path in sorted((work / lang / voice).glob(f"{n}_*.wav")):
                    audio, rate = soundfile.read(path)
                    padded = np.pad(resample_poly(audio, 16000, rate), (4000, 8000)).astype("float32")
                    parts = list(model.transcribe(padded, language=lang, beam_size=1, temperature=0,
                                                  condition_on_previous_text=False, without_timestamps=True)[0])
                    if heard(" ".join(p.text for p in parts), lang) == heard(text, lang):
                        good.append((np.mean([p.avg_logprob for p in parts]), clean(audio, rate)))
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
(say if sys.argv[1] == "dire" else choose)(Path(sys.argv[2]), sys.argv[3:] or VOICES)
