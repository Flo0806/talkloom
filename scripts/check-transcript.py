#!/usr/bin/env python3
"""Checks a Talkloom transcript against its audio.

Usage: check-transcript.py <Transkript.json> [audio folder]

Asserts: no known Whisper hallucination lines, no empty turns, turns in time order, word times
ascending inside each segment and within it, every speaker who talks is in it, and segments lie
on real speech of their own speaker (energy of their file, 10 ms frames). Exit 1 on a failure.
Needs ffmpeg and numpy.
"""

import json
import subprocess
import sys
from pathlib import Path

import numpy as np

# Subtitle credits Whisper learned from TV: never said in a recording.
HALLUCINATIONS = [
    "untertitel im auftrag des zdf",
    "untertitel der amara.org-community",
    "untertitelung des zdf",
    "untertitelung im auftrag",
    "vielen dank fürs zuschauen",
    "danke fürs zuschauen",
    "copyright wdr",
    "swr 2020",
    "subtitles by the amara.org community",
    "thanks for watching",
]
SPEECH_RMS = 0.01
# A segment counts as on speech when this share of its frames is louder than SPEECH_RMS.
ON_SPEECH_SHARE = 0.2
# Share of segments that must lie on speech; the rest are short words drowned in noise.
MIN_ON_SPEECH = 0.9


def energy(path: Path) -> np.ndarray:
    """RMS per 10 ms, streamed so hours of audio stay small."""
    p = subprocess.Popen(
        ["ffmpeg", "-v", "error", "-i", str(path), "-ac", "1", "-ar", "16000", "-f", "f32le", "-"],
        stdout=subprocess.PIPE,
    )
    frames, rest = [], b""
    while chunk := p.stdout.read(160 * 4 * 4096):
        data = rest + chunk
        usable = len(data) // (160 * 4) * 160 * 4
        x = np.frombuffer(data[:usable], dtype=np.float32).reshape(-1, 160)
        frames.append(np.sqrt((x**2).mean(axis=1)))
        rest = data[usable:]
    p.wait()
    return np.concatenate(frames) if frames else np.zeros(0)


def main() -> int:
    transcript = Path(sys.argv[1])
    folder = Path(sys.argv[2]) if len(sys.argv) > 2 else transcript.parent
    data = json.loads(transcript.read_text())
    header, turns = data["header"], data["turns"]
    failures: list[str] = []

    def fail(message: str) -> None:
        if len(failures) < 30:
            print("FAIL", message)
        failures.append(message)

    segments = [s for t in turns for s in t["segments"]]
    last_start = -1
    for n, turn in enumerate(turns):
        if not turn["text"].strip() or not turn["segments"]:
            fail(f"turn {n} is empty")
        if turn["startMs"] < last_start:
            fail(f"turn {n} starts before the one before it")
        last_start = turn["startMs"]
    for s in segments:
        text = s["text"].lower()
        if any(h in text for h in HALLUCINATIONS):
            fail(f"hallucination at {s['startMs']} ms: {s['text']!r}")
        previous = s["startMs"] - 1
        for word in s.get("words", []):
            if word["startMs"] < previous or word["endMs"] < word["startMs"]:
                fail(f"word times go back at {word['startMs']} ms in {s['text']!r}")
                break
            if word["startMs"] < s["startMs"] - 50 or word["endMs"] > s["endMs"] + 50:
                fail(f"word {word['text']!r} outside its segment at {s['startMs']} ms")
                break
            previous = word["startMs"]

    energies = [energy(folder / name) for name in header["files"]]
    on_speech = 0
    for s in segments:
        e = energies[s["speaker"]]
        a, b = s["startMs"] // 10, max(s["endMs"] // 10, s["startMs"] // 10 + 1)
        if a < len(e) and (e[a:b] > SPEECH_RMS).mean() > ON_SPEECH_SHARE:
            on_speech += 1
    share = on_speech / max(1, len(segments))
    if share < MIN_ON_SPEECH:
        fail(f"only {on_speech}/{len(segments)} segments lie on speech of their speaker")
    present = {s["speaker"] for s in segments}
    for index, (name, e) in enumerate(zip(header["speakers"], energies)):
        talks = (e > SPEECH_RMS).sum() / 100 > 10  # more than 10 s of sound
        if talks and index not in present:
            fail(f"{name} talks but is not in the transcript")

    print(
        f"{transcript.name}: {len(turns)} turns, {len(segments)} segments, "
        f"{on_speech}/{len(segments)} ({share:.1%}) on speech, "
        f"speakers {len(present)}/{len(header['speakers'])}, {len(failures)} failures"
    )
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
