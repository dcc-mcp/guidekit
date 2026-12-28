"""Local acceptance sender. Python 3.12 stdlib only. No input injection."""
import argparse
import json
import math
import statistics
import subprocess
import time
from stream_client import EXE, HERE, THEME, Sender, curve_point, log, paced, point, screen

def stats(values):
    values = sorted(values)
    return dict(n=len(values), median=round(statistics.median(values), 3),
                p95=round(values[math.ceil(len(values)*.95)-1], 3),
                max=round(max(values), 3))


def measure(acks):
    commits = list({a["batch"]:a for a in acks if a["changed"]}.values())
    intervals = [b["completed_ms"]-a["completed_ms"] for a,b in zip(commits,commits[1:])]
    return dict(append_rtt_ms=stats([a["roundtrip_ms"] for a in acks]),
                host_work_ms=stats([a["work_ms"] for a in commits]),
                interval_ms=stats(intervals), over25=sum(x>25 for x in intervals),
                batches=len(commits))


def draw_sketch(s, w, h):
    data = json.loads((HERE/"sketch.json").read_text(encoding="utf8"))
    k = min(w*.94/2048, (h-190)/880)
    left, top = (w-2048*k)/2, (h-880*k)/2-14
    n = len(s.sent)
    start = time.perf_counter()
    for mark in data["marks"]:
        keys = [(left+p["x"]*k, top+p["y"]*k) for p in mark["points"]]
        name = mark["id"]
        s.send("begin", id=name, color=mark["color"], width=mark["width"]*.94*k,
               points=[point(*keys[0])])
        distances = [0]
        for a,b in zip(keys,keys[1:]):
            distances.append(distances[-1]+math.dist(a,b))
        if distances[-1]>0:
            steps = max(3, round(distances[-1]/(k*10)))
            def sample(i):
                d = distances[-1]*(i/steps)
                j = next(j for j in range(1,len(keys)) if distances[j]>=d)
                u = j-1+(d-distances[j-1])/(distances[j]-distances[j-1])
                return point(*curve_point(keys,u))
            paced(s,name,sample,steps,THEME["rate"])
        s.send("end",id=name)
        time.sleep(THEME["lift_ms"]/1000)
    assert s.receipts[-1]["strokes"]==len(data["marks"])
    return dict(events=len(s.sent)-n,strokes=len(data["marks"]),
                seconds=round(time.perf_counter()-start,3))


def demo(args):
    x,y,pw,ph,dpr = screen()
    w,h = math.floor(pw/dpr),math.floor(ph/dpr)
    x0,y0 = w*.14,h*.45
    px,py = x+round(x0*dpr),y+round(y0*dpr)
    s = Sender(["--seconds",str(args.hold+90),"--probe",str(px),str(py)])
    paper = None
    try:
        if args.paper:
            paper = subprocess.Popen([EXE,"--test-paper-for",str(s.p.pid)])
        print("Host",s.p.pid,"paper",paper.pid if paper else None,flush=True)
        info = s.send("open",protocol="guidekit.ink.v1",surface=dict(
            id="primary",scale=1,theme="light",clip=dict(x=0,y=0,width=w,height=h)))
        assert abs(info["dpr"]-dpr)<.001
        first=s.send("begin",id="wave",width=6,color="#007AFF",points=[point(x0,y0)])
        def wave(i):
            return point(x0+w*.72*i/480,y0-h*.104*math.sin(i*math.pi/60))
        first_half=paced(s,"wave",wave,120,120)
        print("Held at 121 live points",flush=True)
        time.sleep(args.pause)
        assert first_half[-1]["points"]==121 and first_half[-1]["active"]
        second=paced(s,"wave",lambda i: wave(120+i),360,120)
        end=s.send("end",id="wave")
        assert end["strokes"]==1 and not end["active"]
        s.send("begin",id="trial",width=10,color="#EE4736",points=[point(x0,y0)])
        paced(s,"trial",lambda i:point(x0+w*.64*i/100,y0+h*.16*i/100),100,120)
        print("Red trial over committed blue",flush=True)
        time.sleep(args.pause)
        cancel=s.send("cancel",id="trial")
        assert cancel["strokes"]==1 and not cancel["active"]
        print("Cancelled red only",flush=True)
        time.sleep(args.pause)
        clear=s.send("clear")
        assert not clear["visible"] and clear["strokes"]==0
        stale=s.send("append",stale=True,id="trial",points=[point(x0,y0)])
        assert stale["last_seq"]==clear["seq"]
        print("Cleared, late append rejected",flush=True)
        time.sleep(args.pause)
        checks=[json.loads(l)["data"] for l in log(s.p.pid).read_text(encoding="utf8").splitlines()
                if '"action":"stream_probe"' in l]
        assert [v["rgb"] for v in checks[-4:-1]]==["007AFF","EE4736","007AFF"]
        assert checks[-1]["alpha"]==0
        summary=dict(pid=s.p.pid, paper_pid=paper.pid if paper else None, dpi=96*dpr,
                     handshake_rtt_ms=info["roundtrip_ms"],first_dot_rtt_ms=first["roundtrip_ms"],
                     before_pause=measure(first_half), after_pause=measure(second),
                     lift_ms=end["roundtrip_ms"],cancel_ms=cancel["roundtrip_ms"],
                     clear_ms=clear["roundtrip_ms"],probe=checks[-4:])
        if args.sketch:
            summary["sketch"]=draw_sketch(s,w,h)
        else:
            s.send("begin",id="disconnect",color="#007AFF",width=4,points=[point(x0,y0)])
        assert all(a["status"]=="applied" or a is stale for a in s.receipts)
        report=EXE.with_name(f"live-result-{s.p.pid}.json")
        report.write_text(json.dumps(dict(summary=summary,receipts=s.receipts),indent=2),encoding="utf8")
        print(json.dumps(summary),flush=True)
        try:
            s.p.wait(timeout=args.hold)
        except subprocess.TimeoutExpired:
            pass
    finally:
        s.finish()
        if paper:
            paper.wait(timeout=5)
        rows=[json.loads(l) for l in log(s.p.pid).read_text(encoding="utf8").splitlines()]
        assert rows[-1]["data"]["panel_gone"]
        assert [r for r in rows if r["action"]=="removed"][-1]["data"]["gone"]
        assert [r for r in rows if r["action"]=="stream_closed"][-1]["data"]["code"]==0
        print("Clean exit",flush=True)


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--paper",action="store_true",help="Add an independent, solid white native test window")
    parser.add_argument("--sketch",action="store_true",help="Generate street sketch samples after clear")
    parser.add_argument("--hold",type=int,default=0,choices=range(0,1701),metavar="SECONDS")
    parser.add_argument("--pause",type=float,default=.5)
    demo(parser.parse_args())
