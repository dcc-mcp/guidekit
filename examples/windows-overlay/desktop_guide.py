"""A local GuideKit lesson. No browser input, navigation or asset requests."""
import argparse
from datetime import datetime, timezone
import json
import math
import queue
import subprocess
import threading
import time

from stream_client import EXE, HERE, THEME, Sender, point, screen


class Moved(Exception):
    pass


class Stability:
    """Invalidate on first change. Require fresh, matching observations to show."""
    def __init__(self, settle=.32, lease=.105, motion_quiet=.65):
        self.settle=settle
        self.lease=lease
        self.motion_quiet=motion_quiet
        self.resume_after=0
        self.snapshot=(0,0,0,None)
        self.reason="startup"
        self.expired=None
        self.expirations=0
        self.lock=threading.Lock()

    def observe(self,sample,now):
        with self.lock:
            self._observe(sample,now)

    def _observe(self,sample,now):
        last,since,count,old=self.snapshot
        # Chrome can report the first scroll offset, keep returning that
        # same intermediate rectangle, then post a final offset ~0.5s later.
        # Extend only the no-drawing phase. Do not extend a stale observation.
        if sample["state"] in ("motion","blocked"):
            self.resume_after=now+self.motion_quiet
        if sample["state"]=="retry":
            return
        if old and sample["state"]==old["state"]=="matched":
            same=all(old.get(k)==sample.get(k) for k in ("extent","step","disclosure"))
            for k in ("page","box"):
                a,b=old[k] or [],sample[k] or []
                same &= len(a)==len(b) and all(abs(x-y)<=1 for x,y in zip(a,b))
            if same:
                sample=old
        # When a fresh matching sample is already available, don't hide
        # retrospectively just because a prior interval was long. A real
        # expiry, motion or geometry change always requires resettling.
        gap=now-last>self.lease
        reacquire=(self.expired==last or count<3 or last-since<self.settle)
        if sample!=old or (gap and reacquire) or sample["state"]!="matched":
            self.reason=(sample["state"] if sample["state"]!="matched" else
                         "sample_gap" if sample==old else "new_geometry")
            since,count=now,0
        self.snapshot=(now,since,count+1,sample)

    def current(self,now):
        with self.lock:
            last,since,count,sample=self.snapshot
            if now-last>self.lease:
                if sample and sample["state"]=="matched" and self.expired!=last:
                    self.expirations+=1
                self.expired=last
                return None
            if (sample and sample["state"]=="matched" and count>=3 and now-since>=self.settle
                    and now>=self.resume_after):
                return sample
        return None

    def cause(self,now):
        last,_,_,sample=self.snapshot
        if sample and sample["state"]=="matched" and now-last>self.lease:
            return "lease_expired"
        return self.reason

_log_lock=threading.Lock()
def report(tag,*fields):
    with _log_lock:
        utc=datetime.now(timezone.utc).isoformat(timespec="milliseconds")
        print(" ".join(map(str,(utc,f"{time.perf_counter()*1000:.3f}",tag,*fields))),flush=True)


class Observer:
    def __init__(self, hwnd, routes):
        self.p = self._start_process(hwnd,routes)
        self.guard=Stability()
        self.wake=threading.Event()
        self.blocked=threading.Event()
        self.stop = threading.Event()
        self.shutdown=None
        self.t = threading.Thread(target=self.poll, daemon=True,name="guide-anchor-reader")
        self.t.start()

    def _start_process(self,hwnd,routes):
        return subprocess.Popen([EXE.with_name("GuideAnchor.exe"),str(hwnd),routes],
                                stdin=subprocess.PIPE,stdout=subprocess.PIPE)

    def _request(self):
        return b"observe\n"

    def poll(self):
        reads=0
        slow=0
        longest=0
        try:
            while not self.stop.is_set():
                started=time.perf_counter()
                interrupted=False
                self.p.stdin.write(self._request())
                self.p.stdin.flush()
                while True:
                    raw=self.p.stdout.readline()
                    if not raw or self.stop.is_set(): return
                    try:
                        sample=json.loads(raw)
                    except (ValueError,UnicodeError):
                        sample={"state":"bad_sample"}
                    if self.blocked.is_set():
                        interrupted=True
                        self.blocked.clear()
                        self.guard.observe({"state":"blocked"},time.perf_counter())
                        self.wake.set()
                    last,_,_,before=self.guard.snapshot
                    now=time.perf_counter()
                    if sample["state"]=="motion":
                        interrupted=True
                    if sample["state"]=="matched" and now-started>self.guard.lease:
                        sample={"state":"slow_read"}
                    elif sample["state"]=="matched" and interrupted:
                        sample={"state":"superseded"}
                    self.guard.observe(sample,now)
                    if before and before["state"]=="matched":
                        gap=now-last
                        reads+=1
                        longest=max(longest,gap)
                        if gap>self.guard.lease:
                            slow+=1
                            report("gap_ms",round(gap*1000,2),"read_ms",round((now-started)*1000,2))
                    if self.guard.snapshot[-1]!=before:
                        self.wake.set()
                        report("anchor",sample)
                    if sample["state"]!="motion": break
                self.stop.wait(.004 if sample["state"]=="retry" else .010 if sample["state"]=="matched" else .065)
        except (OSError, ValueError):
            if not self.stop.is_set(): raise
        finally:
            report("observer_summary","sample_pairs",reads,"late_pairs",slow,
                   "lease_expirations",self.guard.expirations,"longest_returned_gap_ms",round(longest*1000,2))
            self.guard.observe({"state":"closed"},time.perf_counter())
            self.wake.set()

    def current(self):
        if self.stop.is_set() or self.blocked.is_set():
            return None
        return self.guard.current(time.perf_counter())

    def cause(self):
        return "native_invalidation" if self.blocked.is_set() else self.guard.cause(time.perf_counter())

    def stop_observing(self):
        self.stop.set()
        self.guard.observe({"state":"closed"},time.perf_counter())
        self.wake.set()

    def close(self):
        if self.shutdown is not None:
            return self.shutdown
        self.stop_observing()
        # Only one small request can be outstanding. Closing the write end
        # sends EOF without waiting for a blocked readline on the other pipe.
        start=time.perf_counter()
        try:
            self.p.stdin.close()
        except BrokenPipeError:
            pass
        forced=False
        waited=None
        try:
            try:
                self.p.wait(timeout=3)
            except subprocess.TimeoutExpired:
                waited=(time.perf_counter()-start)*1000
                if self.p.poll() is None:
                    forced=True
                    # Only the retained Popen handle, never a PID search.
                    self.p.terminate()
                self.p.wait(timeout=1.5)
        finally:
            self.t.join(timeout=1)
            if not self.t.is_alive():
                self.p.stdout.close()
            self.shutdown=dict(pid=self.p.pid,code=self.p.poll(),forced=forced,
                before_terminate_ms=waited,reader_joined=not self.t.is_alive(),
                elapsed_ms=(time.perf_counter()-start)*1000)
            report("anchor_shutdown",self.shutdown)
        if self.t.is_alive():
            raise TimeoutError("GuideAnchor reader did not stop")
        return self.shutdown


def evaluate(guide, step, previous):
    facts = {}
    for row in guide["steps"]:
        if row["id"]==step:
            break
        facts[row["condition"]] = True
    request = dict(guide=guide, facts=facts, previous_step=previous)
    engine = subprocess.run([EXE.with_name("guidekit.exe"),"evaluate"],
                            input=json.dumps(request).encode(),capture_output=True,
                            check=True,timeout=3)
    result = json.loads(engine.stdout)
    if result["status"]!="active" or result["step_id"]!=step:
        raise ValueError("Guide and observed routes disagree")
    return result


def layout(sample, screen_info, side):
    _,_,pw,ph,k = screen_info
    def logical(box):
        x,y,w,h=box
        return x/k,y/k,w/k,h/k
    x,y,w,h=logical(sample["page"])
    if w<345 or h<213 or x<0 or y<0 or x+w>pw/k+24 or y+h>ph/k+24:
        return None
    left=side=="left"
    box=logical(sample["box"]) if sample["box"] else None
    if box:
        a,b,bw,bh=box
        if bw>465 or bh>165 or bw<6 or bh<6:
            return None
        if a<x+6 or b<y+6 or a+bw>x+w-6 or b+bh>y+h-6:
            return None
        if (a<x or b<y or a+bw>x+w or b+bh>y+h):
            return None
        mid=b+bh/2
    else:
        mid=y+h*.50
    # The panel expands away from the target, keeping the arrow tip fixed.
    # Prefer a side. If the page is narrow, use its upper or lower free area.
    W,H=panel_size("full")
    if box:
        before,after=a-x,x+w-a-bw
        prefer=before if left else after
        if w<2220 or prefer<W+110:
            left=before>=after
        space=(before if left else after)-94
        if space>=W*.87:
            px=1 if left else 0
            ax=a-77 if left else a+bw+77
            if w>=2220:
                margin=(w-1280)/2-18
                ax=min(ax,x+margin) if left else max(ax,x+w-margin)
                space=min(space,margin-18)
            maximum=min(1.75,space/W,(h-38)/H)
            margin=H*maximum/2+12
            ay=max(y+margin,min(y+h-margin,mid-26))
            return box,(ax,ay),(px,.5),maximum,"side"
        upper=b-y
        lower=y+h-b-bh
        above=upper>lower
        maximum=min(1.5,(w-30)/W,(max(upper,lower)-59)/H)
        if maximum<.80:
            cw,ch=panel_size("compact")
            maximum=min(1.25,(w-16)/cw,(max(upper,lower)-43)/ch)
            if maximum<.72: return None
            return box,(x+w/2,b-34 if above else b+bh+34),(.5,1 if above else 0),maximum,"compact"
        return box,(x+w/2,b-48 if above else b+bh+48),(.5,1 if above else 0),maximum,"vertical"
    maximum=min(1.5,(w-34)/W,(h-65)/H)
    return None,(x+min(w*.5,310),mid-18),(.5,.5),maximum,"scroll"


def panel_size(kind):
    return (390,121) if kind=="compact" else (368,218)


class Hand:
    def __init__(self,sender,valid,dark,restore=False):
        self.s,self.valid=sender,valid
        self.restore=restore
        colors=THEME["dark" if dark else "light"]
        self.ink,self.blue,self.mark,self.soft,self.paper=[colors[k] for k in ("ink","accent","pen","hint","paper")]

    def send(self,*args,**kwargs):
        if not self.valid():
            raise Moved()
        return self.s.send(*args,**kwargs)

    def stroke(self,pts,width=3.5,frames=7):
        name="path."+str(self.s.seq)
        if self.restore:
            self.send("begin",id=name,width=width*THEME["pen_width"]/3.6,
                      color=self.mark,points=[point(*p) for p in pts])
            self.send("end",id=name)
            return
        self.send("begin",id=name,width=width*THEME["pen_width"]/3.6,color=self.mark,points=[point(*pts[0])])
        group=max(1,math.ceil((len(pts)-1)/frames))
        for at in range(1,len(pts),group):
            self.send("append",id=name,points=[point(*p) for p in pts[at:at+group]])
        self.send("end",id=name)
        time.sleep(THEME["lift_ms"]/1000)

    def arrow(self,a,b,bend):
        dx,dy=b[0]-a[0],b[1]-a[1]
        path=[]
        for i in range(23):
            t=i/22
            path.append((a[0]+dx*t,a[1]+dy*t+bend*4*t*(1-t)))
        self.stroke(path,4.1,11)
        theta=math.atan2(dy-4*bend,dx)
        def tip(alpha):
            return b[0]-24*math.cos(theta+alpha),b[1]-24*math.sin(theta+alpha)
        self.stroke([tip(-.54),b,tip(.54)],4.1,2)

    def outline(self,box,step):
        x,y,w,h=box
        cx,cy=x+w/2,y+h/2
        icon=step=="site"
        rx=w/2+(2 if icon else 11)
        ry=h/2+(2 if icon else 6)
        power=1 if icon else .44
        def rounded(v):
            return math.copysign(abs(v)**power,v)
        curve=[]
        for i in range(69):
            a=-1.97+i*math.tau/66
            curve.append((cx+rx*rounded(math.cos(a))+1.2*math.sin(3*a),
                          cy+ry*rounded(math.sin(a))+.9*math.cos(5*a)))
        self.stroke(curve,3.2 if icon else 3.0,14)
        return cx,cy,rx,ry

    def draw(self,step,index,n,title,note,where,collapsed,scale,style):
        box,anchor,pivot,limit,kind=where
        ax,ay=anchor
        if collapsed:
            title="点开 Assets 列表"
        if box:
            cx,cy,rx,ry=self.outline(box,step)
            if kind=="side":
                sign=1 if pivot[0]==1 else -1
                self.arrow((ax+sign*6,ay),(cx-sign*(rx+7),cy),-15)
            else:
                sign=1 if pivot[1]==1 else -1
                self.arrow((ax,ay),(cx,cy-sign*(ry+5)),0)
        else:
            self.arrow((ax+110,ay+limit*102+2),(ax+101,ay+limit*102+38),2)
        def run(x,y,s,t,c):
            return dict(position=point(x,y),font_size=s,text=t,color=c)
        lines=[run(22,16,22,f"{index:02d} / {n:02d}    DCC Buddy",self.soft),
               run(21,53,32,title,self.ink),
               run(23,98,26,note["line"],self.blue),
               run(23,139,26,note["hint"],self.soft)]
        if "extra" in note: lines.append(run(23,176,24,note["extra"],self.ink))
        width,height=panel_size(kind)
        if kind=="compact":
            lines=[run(16,12,23,f"{index:02d} / {n:02d}    {title}",self.ink),
                   run(16,48,22,note["line"],self.blue),
                   run(16,84,19,note["hint"]+("   "+note["extra"] if "extra" in note else ""),self.soft)]
        board=dict(id="lesson",anchor=point(ax,ay),pivot=point(*pivot),
                   width=width,height=height,radius=19,background=self.paper,border=self.mark,lines=lines)
        if style=="t":
            result=self.send("reply",id="lesson",anchor=board["anchor"],pivot=board["pivot"],
                             lines=[line["text"] for line in lines],font_size=20 if kind=="compact" else 26,width=width,
                             interval_ms=55,instant=self.restore,factor=min(limit,scale))
        else:
            result=self.send("panel",board=board,factor=min(limit,scale))
        if result["lettering"]["clipped"]: raise ValueError("Panel overflow")


def run(args):
    display=screen()
    watcher=Observer(args.window,HERE/"desktop-routes.json")
    controls=queue.SimpleQueue()
    try:
        s=Sender(["--lesson","--zoom-controls","--style-controls","--controls-left","--seconds",str(args.seconds),
                  "--bind-window",str(args.window)],keep_history=False,invalidated=watcher.blocked,controls=controls)
    except BaseException:
        watcher.close()
        raise
    drive(watcher,s,controls,display,args.style)


def drive(watcher,s,controls,display,style,tick=None):
    """The same foreground loop runs for real windows and offscreen checks."""
    scale=1.0
    print("Host",s.p.pid,"observer",watcher.p.pid,flush=True)
    try:
        config=json.loads((HERE/"desktop-guide.json").read_text(encoding="utf8"))
        guide=config["guide"]
        ids=[step["id"] for step in guide["steps"]]
        _,_,pw,ph,k=display
        s.send("open",protocol="guidekit.ink.v1",surface=dict(id="lesson",scale=1,theme="light",
               clip=dict(x=0,y=0,width=math.floor(pw/k),height=math.floor(ph/k))))
        shown=previous=last_message=None
        while s.p.poll() is None:
            if tick is not None and not tick(shown):
                break
            current=watcher.current()
            if watcher.p.poll() is not None or not watcher.t.is_alive():
                break
            if shown is not None and shown!=current:
                report("hide",s.seq,watcher.cause())
                report("cleared",s.send("clear")["seq"])
                shown=None
            if current and shown is None:
                step=current["step"]
                note=config["notes"][step]
                where=layout(current,display,note["side"])
                if where:
                    result=evaluate(guide,step,previous)
                    identity=(step,current["disclosure"],style)
                    hand=Hand(s,lambda: watcher.current()==current,note.get("dark",False),
                              restore=last_message==identity)
                    try:
                        report("restore" if hand.restore else "drawing",step)
                        hand.draw(step,ids.index(step)+1,len(ids),result["instruction"],
                                  note,where,current["disclosure"],scale,style)
                        shown=current
                        last_message=identity
                        previous=step
                        report("shown",result,"seq",s.seq)
                    except Moved:
                        report("hide_partial",s.seq,watcher.cause())
                        report("cleared",s.send("clear")["seq"])
            while not controls.empty():
                button=controls.get()
                if button in ("h","t"):
                    report("manual_style",button)
                    last_message=None
                    style=button
                    if shown is not None:
                        s.send("clear")
                        shown=None
                    continue
                if shown is not None and shown==watcher.current():
                    scale=1 if button=="=" else max(.65,min(where[3],scale+(.25 if button=="+" else -.25)))
                    ack=s.send("resize",id="lesson",factor=min(scale,where[3]))
                    report("zoom",ack["lettering"])
            watcher.wake.wait(.012)
            watcher.wake.clear()
    except (BrokenPipeError, EOFError):
        if s.p.wait(timeout=3)!=0:
            raise
    finally:
        watcher.stop_observing()
        try:
            # Do not keep visible ink alive during an unresponsive provider's
            # grace period. End the renderer first, including on error.
            s.finish()
        finally:
            watcher.close()
        print("Closed",s.p.returncode,watcher.p.returncode,flush=True)


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--window",type=int,required=True)
    parser.add_argument("--seconds",type=int,default=600)
    parser.add_argument("--style",choices=("t","h"),default="t")
    run(parser.parse_args())
