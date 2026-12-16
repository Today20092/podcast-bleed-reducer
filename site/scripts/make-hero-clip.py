"""Make the hero clip: public/clip/{original,processed,removed}.m4a and src/data/hero-clip.json.

Usage, from site/:
  uv run --with numpy python scripts/make-hero-clip.py RAW.WAV CLEAN1.wav CLEAN2.wav CLEAN3.wav START SECONDS

RAW is the three-channel original recording; CLEANn are CleanSlate's per-channel exports of it.
Needs ffmpeg on PATH. All three versions share one gain, so their levels stay comparable.
"""

import json
import subprocess
import sys

import numpy as np

raw, *clean = sys.argv[1:5]
START, SECONDS, SR, COLUMNS = int(sys.argv[5]), int(sys.argv[6]), 48000, 160


def load(path, channel=None):
    pan = f"pan=mono|c0=c{channel}" if channel is not None else "anull"
    cmd = ["ffmpeg", "-v", "error", "-ss", str(START), "-t", str(SECONDS), "-i", path,
           "-af", pan, "-ar", str(SR), "-f", "f32le", "-"]
    out = subprocess.run(cmd, capture_output=True, check=True).stdout
    return np.frombuffer(out, dtype=np.float32).astype(np.float64)


R = [load(raw, i) for i in range(3)]
C = [load(p) for p in clean]
n = min(map(len, R + C))
R, C = [x[:n] for x in R], [x[:n] for x in C]
X = [r - c for r, c in zip(R, C)]  # what CleanSlate removed; exports are sample-aligned gain changes

mixes = {"original": sum(R), "processed": sum(C), "removed": sum(X)}
gain = 0.89 / np.max(np.abs(mixes["original"]))
fade = np.ones(n)
f = int(0.04 * SR)
fade[:f], fade[-f:] = np.linspace(0, 1, f), np.linspace(1, 0, f)
for name, signal in mixes.items():
    pcm = (signal * gain * fade).astype(np.float32).tobytes()
    cmd = ["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "1", "-i", "-",
           "-c:a", "aac", "-b:a", "80k", "-movflags", "+faststart", f"public/clip/{name}.m4a"]
    subprocess.run(cmd, input=pcm, check=True)

step = n // COLUMNS


def rms(x):
    return np.sqrt((x[: step * COLUMNS].reshape(COLUMNS, step) ** 2).mean(1))


def level(v):  # dB mapped to 0..1 bar height, so quiet bleed stays visible next to speech
    return np.clip((20 * np.log10(v + 1e-9) + 56) / 46, 0, 1)


lanes = []
for r, c, x in zip(R, C, X):
    lanes.append({
        "speech": [round(float(a), 3) for a in level(rms(c))],
        "removed": [round(float(a), 3) for a in level(rms(x))],
        "gain": [round(float(a), 3) for a in np.clip(rms(c) / np.maximum(rms(r), 1e-9), 0, 1)],
    })

with open("src/data/hero-clip.json", "w") as out:
    json.dump({"seconds": SECONDS, "columns": COLUMNS, "lanes": lanes}, out)
