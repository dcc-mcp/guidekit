"""Isolated lease and lifetime test. The samples are synthetic, the HWND is real.

Runs separately from the Chrome lesson. This script does not read a Chrome
window, simulate user input, change clocks or suspend any other process.
"""
from datetime import datetime, timezone
import json
import time

from desktop_guide import Stability
from stream_client import Sender, log, point


def utc():
    return datetime.now(timezone.utc).isoformat(timespec="milliseconds")


def main():
    guard=Stability()
    sample=dict(state="matched",step="sample",disclosure=False,extent=[700,400],
                page=[0,0,700,400],box=[100,100,90,30])
    sender=Sender(["--seconds","6","--controls-left"])
    details=dict(pid=sender.p.pid,kind="isolated synthetic gap, live native host",start=utc())

    def feed(duration):
        until=time.perf_counter()+duration
        while time.perf_counter()<until:
            guard.observe(sample,time.perf_counter())
            time.sleep(.01)
        guard.observe(sample,time.perf_counter())
        assert guard.current(time.perf_counter())==sample

    def display(instant):
        return sender.send("reply",id="lease",anchor=point(225,268),pivot=point(.5,.5),
            width=365,lines=["GuideKit · Test","独立超时测试"],factor=1,font_size=25,
            interval_ms=28,instant=instant)

    try:
        sender.send("open",protocol="guidekit.ink.v1",
            surface=dict(id="isolated",scale=1,theme="light",clip=dict(x=20,y=150,width=420,height=260)))
        feed(.4)
        first=display(False)
        assert first["lettering"]["shown"]==0 and first["visible"]
        feed(1.35)
        details["injected_gap_start"]=utc()
        t=guard.snapshot[0]
        while guard.current(time.perf_counter()) is not None:
            time.sleep(.001)
        details["expired_ms"]=round((time.perf_counter()-t)*1000,2)
        details["reason"]=guard.cause(time.perf_counter())
        assert details["expired_ms"]>=105 and details["reason"]=="lease_expired"
        clear=sender.send("clear")
        assert not clear["visible"]
        details["clear_ack_ms"]=round((time.perf_counter()-t)*1000,2)
        time.sleep(max(0,t+.26-time.perf_counter()))
        details["injected_gap_end"]=utc()
        details["observed_gap_ms"]=round((time.perf_counter()-t)*1000,2)
        guard.observe(sample,time.perf_counter())
        assert guard.current(time.perf_counter()) is None
        feed(.36)
        restored=display(True)
        assert restored["visible"] and restored["lettering"]["shown"]==restored["lettering"]["total"]
        details["restored_in_full"]=True
        # Leave stdin connected. The host must still honor --seconds.
        sender.p.wait(timeout=9)
    finally:
        sender.finish()
    records=[json.loads(line) for line in log(sender.p.pid).read_text(encoding="utf8").splitlines()]
    assert not [r for r in records if r["action"]=="reveal" and r["data"]["seq"]==restored["seq"]]
    assert sum(r["action"]=="removed" and r["data"]["gone"] for r in records)==2
    assert records[-1]["data"]["panel_gone"]
    assert [r for r in records if r["action"]=="stream_closed"][-1]["data"]["code"]==0
    details.update(clean=True,finished=utc())
    print(json.dumps(details))


if __name__=="__main__":
    main()
