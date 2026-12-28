"""Local NDJSON sender and pen sampling helpers for the native examples."""
import json
import math
import re
import subprocess
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
THEME = json.loads((HERE/"ink-theme.json").read_text(encoding="utf8"))
EXE = HERE.parents[1] / "target/debug/GuideKitOverlay.exe"


def log(pid):
    return EXE.with_name(f"overlay-{pid}.jsonl")


def screen():
    proc = subprocess.Popen([EXE, "--screens"])
    assert proc.wait(timeout=5) == 0
    for line in reversed(log(proc.pid).read_text(encoding="utf8").splitlines()):
        info = json.loads(line)["data"]
        if info.get("Primary"):
            x, y, w, h = map(int, re.findall(r"-?\d+", info["rect"]))
            return x, y, w, h, info["dpi"] / 96
    raise RuntimeError("Primary display not found")


class Sender:
    def __init__(self, args, keep_history=True, invalidated=None, controls=None):
        self.p = subprocess.Popen([EXE, "--stream", *args], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE if invalidated or controls else None, bufsize=0)
        self.listener=None
        if invalidated or controls:
            def listen():
                for line in self.p.stderr:
                    if invalidated and line.strip()==b"guidekit:invalidate":
                        invalidated.set()
                    if controls and line.startswith(b"guidekit:zoom"):
                        controls.put(line.strip()[-1:].decode("ascii"))
            self.listener=threading.Thread(target=listen,daemon=True,name="guide-controls-reader")
            self.listener.start()
        self.seq = 0
        self.keep_history = keep_history
        self.receipts = []
        self.sent = []
        self.ready = threading.Condition()
        self.closed = False
        self.reader = threading.Thread(target=self.read, daemon=True,name="guide-ack-reader")
        self.reader.start()

    def read(self):
        try:
            for line in self.p.stdout:
                t = time.perf_counter()
                ack = json.loads(line)
                with self.ready:
                    n = len(self.receipts)
                    ack["roundtrip_ms"] = round((t-self.sent[n])*1000, 3)
                    self.receipts.append(ack)
                    self.ready.notify_all()
        finally:
            with self.ready:
                self.closed = True
                self.ready.notify_all()

    def drain(self, total):
        with self.ready:
            if not self.ready.wait_for(lambda: self.closed or len(self.receipts)>=total, timeout=8):
                raise TimeoutError("Host acknowledgement timeout")
            if len(self.receipts)<total:
                raise EOFError("Window closed")

    def send(self, op, wait=True, stale=False, **fields):
        if not stale:
            self.seq += 1
        seq = self.seq if not stale else self.seq-1
        raw = (json.dumps(dict(seq=seq, op=op, **fields), separators=(",", ":"))+"\n").encode()
        self.sent.append(time.perf_counter())
        self.p.stdin.write(raw)
        self.p.stdin.flush()
        n = len(self.sent)
        if not wait:
            if n > 16:
                self.drain(n-16)
            return
        self.drain(n)
        ack = self.receipts[n-1]
        assert ack["seq"] == seq, ack
        assert ack["status"] == ("error" if stale else "applied"), ack
        if not self.keep_history:
            with self.ready:
                self.receipts.clear()
                self.sent.clear()
        return ack

    def finish(self):
        try:
            self.p.stdin.close()
        except BrokenPipeError:
            pass
        try:
            self.p.wait(timeout=6)
        except subprocess.TimeoutExpired:
            self.p.terminate()
            self.p.wait(timeout=1.5)
            raise
        finally:
            for thread,pipe in ((self.reader,self.p.stdout),(self.listener,self.p.stderr)):
                if thread:
                    thread.join(timeout=1)
                    if not thread.is_alive():
                        pipe.close()
        if self.reader.is_alive() or (self.listener and self.listener.is_alive()):
            raise TimeoutError("Overlay pipe reader still active")
        if self.p.returncode:
            raise RuntimeError(f"Overlay failed with exit code {self.p.returncode}")


def point(x, y):
    return dict(x=round(x, 4), y=round(y, 4))


def paced(sender, name, samples, count, rate):
    """Generate each sample at its actual send time. Never send the future path."""
    t0 = time.perf_counter()
    first = len(sender.sent)
    for i in range(1, count+1):
        delay = t0+i/rate-time.perf_counter()
        if delay > 0:
            time.sleep(delay)
        sender.send("append", wait=False, id=name, points=[samples(i)])
    sender.drain(first+count)
    acks = sender.receipts[first:first+count]
    assert all(a.get("op")=="append" and a["status"]=="applied" for a in acks)
    return acks


def curve_point(keys, u):
    # Sample a short Catmull-Rom section on demand. The keys are a design
    # fixture. Only the next generated point crosses the process boundary.
    j = min(int(u), len(keys)-2)
    t = u-j
    p = [keys[max(0,min(j+k,len(keys)-1))] for k in (-1,0,1,2)]
    def axis(a,b,c,d):
        return b+.5*t*((c-a)+t*((2*a-5*b+4*c-d)+t*(3*(b-c)+d-a)))
    return [axis(*channel) for channel in zip(*p)]
