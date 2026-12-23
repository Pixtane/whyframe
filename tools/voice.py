#!/usr/bin/env python3
"""Offline English voice for whyframe (Kokoro, Apache-2.0).

    whyframe render video.why --voice "python3 tools/voice.py"

whyframe passes a file whose lines are `out.wav<TAB>text`. The first run downloads the
model (about 120 MB) next to this script, or into $WHYFRAME_VOICE_DIR.
Options before the list file: --name af_heart, --speed 0.95
Needs: pip install kokoro-onnx
"""
import argparse
import os
import pathlib
import sys
import urllib.request
import wave

BASE = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/"
FILES = ("kokoro-v1.0.int8.onnx", "voices-v1.0.bin")


def models():
    folder = pathlib.Path(os.environ.get("WHYFRAME_VOICE_DIR") or pathlib.Path(__file__).parent / "voice-model")
    folder.mkdir(parents=True, exist_ok=True)
    for name in FILES:
        path = folder / name
        if not path.exists():
            print(f"downloading {name} (once)", file=sys.stderr)
            part = path.with_suffix(".part")
            urllib.request.urlretrieve(BASE + name, part)
            part.replace(path)
    return [str(folder / name) for name in FILES]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--name", default="af_heart")
    ap.add_argument("--speed", type=float, default=0.95)
    ap.add_argument("list")
    a = ap.parse_args()
    try:
        import numpy as np
        from kokoro_onnx import Kokoro
    except ImportError:
        sys.exit("voice.py needs kokoro-onnx: pip install kokoro-onnx")
    tts = Kokoro(*models())
    with open(a.list, encoding="utf-8") as f:
        for line in f:
            out, text = line.rstrip("\n").split("\t", 1)
            samples, rate = tts.create(text, voice=a.name, speed=a.speed, lang="en-us")
            pcm = (np.clip(samples, -1, 1) * 32767).astype("<i2")
            with wave.open(out, "wb") as w:
                w.setnchannels(1)
                w.setsampwidth(2)
                w.setframerate(rate)
                w.writeframes(pcm.tobytes())


if __name__ == "__main__":
    main()
