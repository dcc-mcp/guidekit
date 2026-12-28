"""Windows-only, non-presenting observer fault integration tests.

Use only the explicitly isolated commands. A synthetic anchor is fed to
the production Observer/drive loop. UIA, the pipe endpoints, the native
message pumps, the Rust stream and the ink DIB are real.
"""
import json
import queue
import subprocess
import sys
import threading
import time
from pathlib import Path
from unittest.mock import patch

import desktop_guide as guide
import stream_client as client
from verify_process import inspect_child, inspect_self, save, sha, utc

CASES=("normal","quiet","late","late-motion","async","close-inflight","stubborn","hang-uia")
Popen=subprocess.Popen


class Tap:
    def __init__(self,pipe):
        self.pipe=pipe
        self.data=bytearray()

    def write(self,raw):
        size=self.pipe.write(raw)
        self.data.extend(raw[:size])
        return size

    def readline(self):
        raw=self.pipe.readline()
        self.data.extend(raw)
        return raw

    def __iter__(self):
        while True:
            raw=self.readline()
            if not raw:
                break
            yield raw

    def __getattr__(self,name):
        return getattr(self.pipe,name)


class Children:
    """Record processes created by the Python harness, including evaluate."""
    def __init__(self,folder,binary):
        self.folder=folder
        self.binary=binary
        self.all=[]

    def launch(self,argv,*args,**kwargs):
        exe=Path(argv[0]).resolve()
        assert exe.parent==self.binary
        # Do not allow the acceptance route to start an interactive program.
        assert list(argv[1:]) in (["--verify-isolated"],["--stream","--verify-headless"],
                                  ["evaluate"],["--measure-boards"],["stream"])
        prefix=self.folder/f"{len(self.all):02}-{exe.stem}"
        prefix.mkdir()
        spec=dict(argv=list(map(str,argv)),cwd=str(Path.cwd()),sha256_before=sha(exe),
                  commanded_utc=utc(),parent_pid=inspect_self()["pid"])
        save(prefix/"command.json",spec)
        if exe.name=="GuideAnchor.exe":
            with (prefix/"stderr.bin").open("xb") as stderr:
                child=Popen(argv,*args,**kwargs,stderr=stderr,creationflags=subprocess.CREATE_NO_WINDOW)
        else:
            child=Popen(argv,*args,**kwargs,creationflags=subprocess.CREATE_NO_WINDOW)
        start=inspect_child(child)
        taps={}
        self.all.append((child,prefix,start,taps))
        assert start["sha256"]==spec["sha256_before"] and exe.samefile(start["exe"])
        if exe.name!="guidekit.exe" and not getattr(self,"bulk",False):
            for name in ("stdin","stdout","stderr"):
                stream=getattr(child,name)
                if stream is not None:
                    taps[name]=Tap(stream)
                    setattr(child,name,taps[name])
        else:
            # subprocess.run calls communicate directly; retain its byte streams.
            original=child.communicate
            def communicate(input=None,**kw):
                out,err=original(input,**kw)
                for name,raw in (("stdin",input),("stdout",out),("stderr",err)):
                    (prefix/(name+".bin")).write_bytes(raw or b"")
                return out,err
            child.communicate=communicate
        return child

    def finish(self):
        unexpectedly_live=[]
        for child,prefix,start,taps in self.all:
            if child.poll() is None:
                unexpectedly_live.append(child.pid)
                child.terminate()
                child.wait(timeout=3)
            for name,tap in taps.items():
                (prefix/(name+".bin")).write_bytes(tap.data)
            final=inspect_child(child)
            save(prefix/"result.json",dict(initial=start,final=final,returncode=child.returncode))
            assert final["signalled"] and final["ended"] and final["created"]==start["created"]
            assert final["sha256"]==start["sha256"] and final["exit_code"]==child.returncode
        assert not unexpectedly_live,unexpectedly_live


class Controlled(guide.Observer):
    def __init__(self,exe):
        self.exe=exe
        self.request=queue.SimpleQueue()
        self.began=None
        self.last_good=None
        super().__init__(None,None)

    def _start_process(self,hwnd,routes):
        return subprocess.Popen([self.exe,"--verify-isolated"],stdin=subprocess.PIPE,stdout=subprocess.PIPE)

    def _request(self):
        try:
            op=self.request.get_nowait()
        except queue.Empty:
            return super()._request()
        self.began=time.perf_counter()
        self.last_good=self.guard.snapshot[0]
        guide.report("fixture_request",op)
        return (op+"\n").encode("ascii")


def run(case,folder,binary):
    assert case in CASES and sys.flags.optimize==0
    folder.mkdir(exist_ok=False)
    guide.EXE=client.EXE=binary/"GuideKitOverlay.exe"
    children=Children(folder,binary)
    history=[]
    started=time.perf_counter()
    scheduled=False
    first=None
    stable=None
    current_tick=None
    requested="late" if case=="close-inflight" else case
    recovering=case in ("late","late-motion","async")
    forced=case in ("stubborn","hang-uia")
    ticks=[]
    cleared=None
    early_end=False
    waiting_seen=False
    with patch.object(subprocess,"Popen",children.launch):
        try:
            obs=Controlled(binary/"GuideAnchor.exe")
            buttons=queue.SimpleQueue()
            sender=client.Sender(["--verify-headless"],invalidated=obs.blocked,controls=buttons)
            original=sender.send
            def send(op,**fields):
                nonlocal cleared
                before=time.perf_counter()
                result=original(op,**fields)
                done=time.perf_counter()
                if op=="clear":
                    cleared=done
                history.append(dict(op=op,seq=result["seq"],start=before,done=done,
                                    instant=fields.get("instant"),visible=result.get("visible")))
                return result
            sender.send=send

            def tick(shown):
                nonlocal scheduled,first,stable,current_tick,early_end,waiting_seen
                now=time.perf_counter()
                if now-started>10:
                    raise TimeoutError("Main test loop deadline")
                if shown is not None and not scheduled:
                    assert shown["box"][0]==70
                    if first is None:
                        first=now
                    if now-first<.10:
                        return True
                    scheduled=True
                    if case=="normal":
                        return False
                    obs.request.put(requested)
                if obs.began is None:
                    return True
                ticks.append(now)
                delay=now-obs.began
                if obs.t.is_alive() and obs.p.poll() is None and shown is None and cleared is not None:
                    waiting_seen=True
                last,since,count,state=obs.guard.snapshot
                if state and state["state"]=="matched" and state["box"][0]==240:
                    if stable is None:
                        stable=since
                    if shown is not None:
                        assert shown["box"][0]==240
                        current_tick=dict(age_ms=(now-since)*1000,samples=count)
                        assert count>=3 and now-since>=obs.guard.settle
                        return False
                if cleared is not None and shown is not None:
                    early_end=True
                    return False
                return recovering or delay < {"quiet":4.1,"stubborn":.65,
                                             "hang-uia":.6,"close-inflight":.22}[case]

            guide.drive(obs,sender,buttons,(0,0,720,480,1),"t",tick)
        finally:
            children.finish()
    assert scheduled and not early_end and not obs.t.is_alive()
    assert obs.shutdown["forced"]==forced and (obs.p.returncode!=0)==forced
    assert not sender.reader.is_alive() and not sender.listener.is_alive() and sender.p.returncode==0
    native=client.log(sender.p.pid)
    raw=native.read_bytes()
    (folder/"host.jsonl").write_bytes(raw)
    rows=[json.loads(line) for line in raw.splitlines()]
    def actions(name):
        return [r["data"] for r in rows if r["action"]==name]
    assert not actions("visible") and not actions("error") and not actions("wheel_subscription")
    boot=actions("headless_start")[0]
    assert not boot["control_visible"] and not boot["wheel_created"]
    assert boot["identity"]["sha256"]==sha(guide.EXE)
    close=actions("stream_closed")[0]
    rust=actions("stream_cli")[0]["identity"]
    assert close["cli_pid"]==rust["pid"] and close["code"]==0 and not close["forced"]
    assert rust["sha256"]==sha(binary/"guidekit.exe")
    assert all(t["joined"] and not t["alive"] for t in close["workers"])
    assert actions("exit")[-1]["panel_gone"] and actions("exit")[-1]["ui_loop_ended"]
    pixels=actions("offscreen_pixels")
    assert all(not r["ink_visible"] and not r["control_visible"] for r in pixels)
    ops=["reply"]+([] if case=="normal" else ["clear"])+(["reply"] if recovering else [])
    assert [r["op"] for r in pixels]==ops, pixels
    assert all((p["ink_pixels"]>0)==(p["op"]=="reply") for p in pixels)
    log=(folder/"00-GuideAnchor"/"stderr.bin").read_text(encoding="utf8")
    assert "hidden_control visible=False" in log
    assert "callbacks registered: 3/3" in log
    if not forced:
        for item in ("callbacks released: 3/3","event thread stopped: True","provider_join=True",
                     "hidden_control_disposed gone=True"):
            assert item in log,log
    if requested in ("late","late-motion","async","hang-uia"):
        assert "provider_enter" in log
        if not forced:
            assert "uia_call_return delayed=True property_read=True" in log
        if case=="async":
            assert "quarantined=True" in log and "background_late_discarded=True" in log
    if case=="stubborn":
        assert "ignore_eof" in log
    if forced:
        assert obs.shutdown["before_terminate_ms"]>=2990
        assert not any("callbacks released" in line for line in log.splitlines())
        assert inspect_child(sender.p)["ended"]["filetime_100ns"]<inspect_child(obs.p)["ended"]["filetime_100ns"]
    if case=="close-inflight":
        assert "emit_late_old_box" in log
    timing=None
    if case!="normal":
        assert cleared and waiting_seen
        gap=obs.began
        first_clear=next(e for e in history if e["op"]=="clear")
        lag=(first_clear["start"]-gap)*1000
        biggest=max((b-a for a,b in zip(ticks,ticks[1:]) if a<gap+.50),default=0)*1000
        max_wait=max((b-a for a,b in zip(ticks,ticks[1:]) if a>=gap and
                      (stable is None or b<stable)),default=0)*1000
        age=(first_clear["start"]-obs.last_good)*1000
        if case!="late-motion":
            assert age>=105 and obs.guard.expirations>=1,(age,obs.guard.expirations)
        assert max_wait<200,max_wait
        assert biggest<170 and lag<300,(biggest,lag)
        timing=dict(ticks=len(ticks),max_early_loop_gap_ms=round(biggest,3),
                    max_tick_gap_during_wait_ms=round(max_wait,3),
                    lease_expirations=obs.guard.expirations,
                    clear_from_last_valid_ms=round(age,3),
                    ack_from_last_valid_ms=round((cleared-obs.last_good)*1000,3),
                    clear_begin_after_request_ms=round(lag,3),
                    clear_ack_after_request_ms=round((cleared-gap)*1000,3),
                    reader_alive_during_blank=waiting_seen,loop_duration_after_request_ms=round((ticks[-1]-gap)*1000,3))
        if recovering:
            assert stable and current_tick
            assert next(e["start"] for e in history if e["start"]>cleared)>=stable+obs.guard.settle
            assert history[-1]["instant"]
            timing["fresh_before_restore"]=current_tick
    result=dict(case=case,completed=utc(),runner_at_measurement=inspect_self(),observer=obs.shutdown,
                control_pid=sender.p.pid,rust=rust,control_threads=close["workers"],
                timing=timing,offscreen=pixels,reader_joined=not sender.reader.is_alive(),
                listener_joined=not sender.listener.is_alive(),
                callback_setup="3/3" if "callbacks registered: 3/3" in log else "not verified",
                hook_teardown="not observed after forced process exit" if forced else "3/3 callbacks, pump joined",
                request_reader_native_id=obs.t.native_id,ack_reader_native_id=sender.reader.native_id,
                controls_reader_native_id=sender.listener.native_id,
                wheel="not registered in offscreen mode",clock="time.perf_counter seconds")
    save(folder/"timeline.json",history)
    save(folder/"case.json",result)
    print(json.dumps(result),flush=True)


def regressions(folder,binary):
    import unittest
    folder.mkdir(exist_ok=False)
    guide.EXE=client.EXE=binary/"GuideKitOverlay.exe"
    import verify_batches
    import verify_guide
    children=Children(folder,binary)
    children.bulk=True
    try:
        with patch.object(subprocess,"Popen",children.launch):
            verify_batches.main(headless=True)
            cases=unittest.defaultTestLoader.loadTestsFromModule(verify_guide)
            result=unittest.TextTestRunner(verbosity=2).run(cases)
            assert result.wasSuccessful() and result.testsRun>=7
    finally:
        children.finish()


if __name__=="__main__":
    directory,bin_dir=Path(sys.argv[2]).resolve(),Path(sys.argv[3]).resolve()
    if sys.argv[1]=="regressions":
        regressions(directory,bin_dir)
    else:
        run(sys.argv[1],directory,bin_dir)
