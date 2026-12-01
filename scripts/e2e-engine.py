#!/usr/bin/env python3
"""End-to-end check of the Talkloom engine with real PipeWire streams, silent (null sink).

Usage: e2e-engine.py [path/to/talkloom]. Exit 0 when every check passes or PipeWire is not running.
"""

import json, os, queue, shutil, signal, subprocess, sys, tempfile, threading, time, wave
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
BIN = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "src-tauri/target/debug/talkloom"
WORK = Path(tempfile.mkdtemp(prefix="talkloom-e2e-"))
REC = WORK / "rec"
RATE = 48000
results = []


def check(name, ok, detail=""):
    results.append((name, ok))
    print(("PASS " if ok else "FAIL ") + name + (f"  ({detail})" if detail else ""), flush=True)


def tone(path, freq, channels, seconds=60):
    t = np.arange(int(RATE * seconds)) / RATE
    s = (0.25 * np.sin(2 * np.pi * freq * t) * 32767).astype(np.int16)
    data = np.repeat(s[:, None], channels, axis=1)
    with wave.open(str(path), "wb") as w:
        w.setnchannels(channels), w.setsampwidth(2), w.setframerate(RATE)
        w.writeframes(data.tobytes())


def play(path, title):
    return subprocess.Popen(
        ["pw-play", "--target", "talkloom-test-sink", "-P", f'{{ media.name="{title}" }}', str(path)],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


class Engine:
    def __init__(self):
        env = dict(os.environ, TALKLOOM_RECORDINGS=str(REC))
        self.p = subprocess.Popen([str(BIN), "--engine"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  text=True, env=env)
        self.q = queue.Queue()
        self.sources = []
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.p.stdout:
            ev = json.loads(line)
            if ev["type"] == "sources":
                self.sources = ev["sources"]
            self.q.put(ev)

    def send(self, cmd):
        self.p.stdin.write(json.dumps(cmd) + "\n")
        self.p.stdin.flush()

    def wait(self, kind, timeout=10, pred=lambda e: True):
        end = time.time() + timeout
        while time.time() < end:
            try:
                ev = self.q.get(timeout=end - time.time())
            except queue.Empty:
                break
            if ev["type"] == "error":
                print("  engine error:", ev)
            if ev["type"] == kind and pred(ev):
                return ev
        return None

    def ids(self, *titles):
        return [next(s["id"] for s in self.sources if s["title"] == t) for t in titles]


def analyse(path):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", str(path), "-f", "f32le", "-ac", "2", "-"],
                         capture_output=True, check=True).stdout
    x = np.frombuffer(raw, dtype=np.float32).reshape(-1, 2)
    mono = x.mean(axis=1)
    spec = np.abs(np.fft.rfft(mono[: RATE * 2]))
    freqs = np.fft.rfftfreq(len(mono[: RATE * 2]), 1 / RATE)
    peaks = {f: spec[np.argmin(abs(freqs - f))] / (spec.max() or 1) for f in (440, 660, 880)}
    return len(x) / RATE, peaks, float(np.abs(x).max())


def ffprobe_duration(path):
    out = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0",
                          str(path)], capture_output=True, text=True).stdout.strip()
    return float(out) if out and out != "N/A" else None


def preflight():
    for tool in ("pw-cli", "pw-play", "ffmpeg", "ffprobe"):
        if not shutil.which(tool):
            sys.exit(f"engine e2e: {tool} is missing")
    if subprocess.run(["pw-cli", "info", "0"], capture_output=True).returncode != 0:
        print("engine e2e: SKIPPED, PipeWire is not running")
        sys.exit(0)
    if not BIN.exists():
        sys.exit(f"engine e2e: {BIN} not built")


def main():
    preflight()
    REC.mkdir(parents=True)
    tone(WORK / "a.wav", 440, 2)
    tone(WORK / "b.wav", 660, 1)
    tone(WORK / "a2.wav", 880, 2)
    sink = subprocess.run(["pw-cli", "create-node", "adapter",
                           "{ factory.name=support.null-audio-sink node.name=talkloom-test-sink "
                           "media.class=Audio/Sink object.linger=true audio.position=[FL FR] }"],
                          capture_output=True, text=True).stdout
    sink_id = sink.split()[1] if sink.startswith("id ") else None
    players = [play(WORK / "a.wav", "Testton A"), play(WORK / "b.wav", "Testton B"),
               play(WORK / "a2.wav", "Testton A")]
    try:
        run_checks(players)
    finally:
        for p in players:
            p.kill()
        subprocess.run(["pw-cli", "destroy", "talkloom-test-sink"], capture_output=True)
        if sink_id:
            subprocess.run(["pw-cli", "destroy", sink_id.rstrip(",")], capture_output=True)
        shutil.rmtree(WORK, ignore_errors=True)
    failed = [n for n, ok in results if not ok]
    print(f"\n{len(results) - len(failed)}/{len(results)} passed")
    sys.exit(1 if failed else 0)


def run_checks(players):
    e = Engine()
    ok = e.wait("sources", pred=lambda ev: {"Testton A", "Testton B"} <= {s["title"] for s in ev["sources"]})
    check("both test streams are listed", ok is not None, str([(s["app"], s["title"]) for s in e.sources]))
    time.sleep(1)
    check("two streams with one title are one source",
          sum(s["title"] == "Testton A" for s in e.sources) == 1, str([s["title"] for s in e.sources]))
    if not ok:
        return
    a, b = e.ids("Testton A", "Testton B")
    tick = e.wait("tick", pred=lambda ev: dict(ev["levels"]).get(a, 0) > 0.005 and dict(ev["levels"]).get(b, 0) > 0.005)
    check("level meters see both streams", tick is not None)

    # Mode both: mix + one track per source.
    e.send({"type": "startRecording", "sources": [a, b], "mode": "both"})
    started = e.wait("recordingStarted")
    check("recording starts", started is not None)
    time.sleep(3)
    e.send({"type": "stopRecording"})
    fin = e.wait("recordingFinished")
    files = {Path(f).name: Path(f) for f in fin["files"]} if fin else {}
    check("mode both writes Mix + 2 tracks", set(files) == {"Mix.flac", "pw-play - Testton A.flac",
                                                          "pw-play - Testton B.flac"}, str(list(files)))
    for name, want, not_want in [("pw-play - Testton A.flac", [440, 880], [660]), ("pw-play - Testton B.flac", [660], [440]),
                                 ("Mix.flac", [440, 660, 880], [])]:
        if name not in files:
            continue
        dur, peaks, mx = analyse(files[name])
        good = all(peaks[f] > 0.3 for f in want) and all(peaks[f] < 0.05 for f in not_want)
        check(f"{name}: content", good, f"dur={dur:.2f}s peaks={ {k: round(v, 2) for k, v in peaks.items()} } max={mx:.2f}")
        check(f"{name}: ~3s and header has length", 2.6 < dur < 3.6 and ffprobe_duration(files[name]) is not None,
              f"dur={dur:.2f} probe={ffprobe_duration(files[name])}")
    check("no partial files left", not list(REC.rglob("*.recording.flac")))

    # Source ends mid-recording: its track keeps running as silence, aligned with the other.
    e.send({"type": "startRecording", "sources": [a, b], "mode": "tracks"})
    e.wait("recordingStarted")
    time.sleep(1.5)
    players[1].kill()
    time.sleep(2)
    e.send({"type": "stopRecording"})
    fin = e.wait("recordingFinished")
    durs = {Path(f).name: analyse(f)[0] for f in fin["files"]} if fin else {}
    vals = list(durs.values())
    check("ended source keeps its track aligned", len(vals) == 2 and abs(vals[0] - vals[1]) < 0.1, str(durs))

    # SIGTERM (what the app's death sends): files are finished cleanly.
    e.send({"type": "startRecording", "sources": [a], "mode": "tracks"})
    started = e.wait("recordingStarted")
    time.sleep(2)
    e.p.send_signal(signal.SIGTERM)
    fin = e.wait("recordingFinished", timeout=5)
    e.p.wait(timeout=5)
    good = fin and all(ffprobe_duration(f) for f in fin["files"]) and not list(REC.rglob("*.recording.flac"))
    check("SIGTERM finishes the file cleanly", bool(good), str(fin))

    # Hard kill: next engine start repairs the leftover.
    e = Engine()
    e.wait("sources", pred=lambda ev: any(s["title"] == "Testton A" for s in ev["sources"]))
    a = e.ids("Testton A")[0]
    e.send({"type": "startRecording", "sources": [a], "mode": "tracks"})
    started = e.wait("recordingStarted")
    time.sleep(2.5)
    e.p.kill()
    e.p.wait()
    leftovers = list(REC.rglob("*.recording.flac"))
    check("hard kill leaves a partial file", len(leftovers) == 1, str(leftovers))
    e = Engine()
    rep = e.wait("repaired")
    if rep:
        dur, peaks, _ = analyse(rep["files"][0])
        check("restart repairs it into a complete file", ffprobe_duration(rep["files"][0]) is not None
              and dur > 2 and peaks[440] > 0.3 and not list(REC.rglob("*.recording.flac")),
              f"{rep['files']} dur={dur:.2f}")
    else:
        check("restart repairs it into a complete file", False, "no repaired event")

    # stdin closed (the app went away without a signal): engine exits by itself.
    e.p.stdin.close()
    try:
        e.p.wait(timeout=5)
        check("engine exits when the app closes stdin", True)
    except subprocess.TimeoutExpired:
        e.p.kill()
        check("engine exits when the app closes stdin", False)


if __name__ == "__main__":
    main()
