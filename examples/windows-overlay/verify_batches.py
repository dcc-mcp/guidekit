"""Pipe bursts to the actual Windows dispatcher. Never wait between input events."""
import json
import subprocess
from collections import Counter

from stream_client import EXE, log, point


class Burst:
    def __init__(self):
        self.events=[]
        self.expected=[]
        self.seq=0
        self.active=False
        self.strokes=self.runs=self.points=0
        self.send("open",protocol="guidekit.ink.v1",
                  surface=dict(id="burst",theme="light",scale=1,
                               clip=dict(x=32,y=166,width=244,height=150)))

    def send(self,op,*,reject=False,duplicate=False,**fields):
        seq=self.seq if duplicate else self.seq+1
        self.events.append(dict(op=op,seq=seq,**fields))
        if reject:
            self.expected.append(dict(status="error",seq=seq,last_seq=self.seq))
            return
        self.seq=seq
        if op=="begin":
            self.active=True
            self.points=len(fields["points"])
        elif op=="append":
            self.points+=len(fields["points"])
        elif op in ("cancel","end","clear"):
            self.active=False
            self.points=0
            if op=="end":
                self.strokes+=1
            elif op=="clear":
                self.strokes=self.runs=0
        elif op=="paint":
            self.strokes+=len(fields["strokes"])
        elif op=="write":
            self.runs+=1
        elif op in ("panel","reply"):
            self.runs=len(fields.get("board",fields)["lines"])
        self.expected.append(dict(status="applied",seq=seq,op=op,active=self.active,
                                  strokes=self.strokes,runs=self.runs,points=self.points,
                                  visible=bool(self.strokes or self.runs or self.active)))

    def line(self,n,size=1):
        self.send("begin",id="a",width=2,color="#104580",points=[point(48,208)])
        for j in range(n):
            self.send("append",id="a",points=[point(48+(i+j)%160,211+j%7) for i in range(size)])

    def run(self,headless=False):
        payload=b"".join(json.dumps(e,separators=(",",":")).encode()+b"\n" for e in self.events)
        options=["--verify-headless"] if headless else ["--seconds","12","--controls-left"]
        p=subprocess.Popen([EXE,"--stream",*options],
                           stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        # One communicate call. EOF immediately follows the final record.
        out,err=p.communicate(payload,timeout=18)
        actual=[json.loads(line) for line in out.splitlines()]
        assert p.returncode==0,(p.pid,err.decode(errors="replace"))
        assert len(actual)==len(self.expected),(p.pid,len(self.expected),len(actual))
        batches=Counter()
        barriers=Counter()
        for i,(ack,expected) in enumerate(zip(actual,self.expected)):
            if headless and "visible" in expected:
                expected=dict(expected,visible=False)
            batch=ack.get("batch")
            if batch is not None:
                batches[batch]+=1
            # Each coalesced append receives the post-batch state.
            if expected.get("op")=="append":
                j=i
                while j+1<len(actual) and actual[j+1].get("batch")==batch:
                    j+=1
                    assert self.expected[j].get("op")=="append",(i,j,batch)
                expected=dict(expected,points=self.expected[j]["points"])
            for key,value in expected.items():
                assert ack.get(key)==value,(p.pid,i,key,value,ack)
            if i and self.expected[i-1].get("op")=="append" and expected.get("op")!="append":
                barriers[expected.get("op","error")]+=1
            if i and batch is not None and actual[i-1].get("batch") is not None:
                assert batch>=actual[i-1]["batch"]
                if batch==actual[i-1]["batch"]:
                    assert expected["op"]==actual[i-1]["op"]=="append"
        assert max(batches.values())<=32
        rows=[json.loads(l) for l in log(p.pid).read_text(encoding="utf8").splitlines()]
        assert rows[-1]["data"]["panel_gone"] and not any(r["action"]=="error" for r in rows)
        assert [r for r in rows if r["action"]=="stream_closed"][-1]["data"]["code"]==0
        print(json.dumps(dict(pid=p.pid,events=len(actual),bytes=len(payload),batches=len(batches),
                              largest=max(batches.values()),barriers=barriers,
                              last=self.events[-1]["op"],clean=True)))
        return max(batches.values())


def main(headless=False):
    b=Burst()
    for n in (1,2,3,31,32,33,65):
        b.line(n)
        b.send("end",id="a")
        b.line(n)
        b.send("cancel",id="a")
        b.line(n)
        b.send("clear")
    for n in (3,4,5):
        b.line(n,256)
        b.send("end",id="a")
        b.send("clear")
    b.line(4)
    b.send("append",id="other",points=[point(54,208)],reject=True)
    b.send("append",id="a",points=[point(54,208)])
    b.send("end",id="a",duplicate=True,reject=True)
    b.send("append",id="a",points=[point(55,209)])
    b.send("write",text="bad",font_size=12,color="#FFFFFF",position=point(45,188),reject=True)
    b.send("end",id="a")
    b.send("write",text="Text",font_size=16,color="#123456",position=point(48,180))
    b.send("paint",strokes=[{"from":point(60,201),"to":point(80,205),"color":"#ABBCDE","width":4}])
    b.send("panel",board=dict(id="p",anchor=point(150,225),pivot=point(.5,.5),
                              width=148,height=60,radius=8,border="#123456",background="#FFFFCC",
                              lines=[dict(text="Hi",position=point(12,12),color="#111111",font_size=18)]),
           factor=1)
    b.send("resize",id="p",factor=1.25)
    b.send("clear")
    b.send("reply",id="q",anchor=point(150,225),pivot=point(.5,.5),lines=["Hi"],
           width=140,font_size=18,factor=1,interval_ms=40)
    b.send("resize",id="q",factor=1.25)
    b.send("clear")
    b.line(3)
    b.send("end",id="a")
    largest=b.run(headless)
    assert largest>1, "No coalescing observed"
    for tail in ("cancel","clear","append"):
        b=Burst()
        b.line(8)
        if tail=="cancel":
            b.send(tail,id="a")
        elif tail=="clear":
            b.send(tail)
        b.run(headless)


if __name__=="__main__":
    main()
