"""Check the real guide configuration through Rust and off-screen GDI+."""
import json
import subprocess
import unittest
from unittest.mock import patch

from desktop_guide import Hand, Stability, evaluate, layout, panel_size
from stream_client import EXE, HERE, point


class Packets:
    def __init__(self):
        self.events=[]
        self.seq=0

    def send(self,op,**fields):
        self.seq+=1
        self.events.append(dict(seq=self.seq,op=op,**fields))
        return {"lettering":{"clipped":False}}


def anchor(y=877,width=1751,height=968):
    return dict(state="matched",step="choose",extent=[width+21,height+192],
                page=[11,181,width,height],box=[145,y,308,27],disclosure=False)


class GuideChecks(unittest.TestCase):
    def test_chrome_intermediate_rectangle_is_never_presented(self):
        s=Stability()
        for i in range(45):
            s.observe(anchor(909),1+i/100)
        self.assertEqual(s.current(1.45),anchor(909))
        s.observe({"state":"motion","code":19},1.5)
        # Host 21616: a first 22px displacement then a 519ms pause in UIA
        # before reporting the actual 444px displacement.
        for i in range(1,52):
            t=1.5+i/100
            s.observe(anchor(931),t)
            self.assertIsNone(s.current(t))
        s.observe({"state":"motion","code":19},2.019)
        for i in range(1,65):
            t=2.019+i/100
            s.observe(anchor(1353),t)
            self.assertIsNone(s.current(t))
        self.assertEqual(s.current(2.68),anchor(1353))
        self.assertIsNone(s.current(2.77))

    def test_deadline_and_retrospective_gap_are_distinct(self):
        s=Stability()
        for i in range(41):
            s.observe(anchor(),1+i/100)
        self.assertEqual(s.current(1.40),anchor())
        # A fresh matching observation arrived before the consumer woke.
        s.observe(anchor(),1.50767)
        self.assertEqual(s.current(1.508),anchor())
        # A real absence of data still fails closed at the original lease.
        self.assertIsNone(s.current(1.613))
        self.assertEqual(s.cause(1.613),"lease_expired")
        s.observe(anchor(),1.751)
        self.assertIsNone(s.current(1.752))
        for i in range(35):
            s.observe(anchor(),1.76+i/100)
        self.assertEqual(s.current(2.11),anchor())
        s.observe({"state":"motion"},2.12)
        self.assertIsNone(s.current(2.12))

    def test_restore_does_not_replay_a_typed_message(self):
        p=Packets()
        hand=Hand(p,lambda:True,False,restore=True)
        hand.draw("choose",5,5,"选择 Windows",dict(line="x64-setup.exe",hint="点文件名"),
                  layout(anchor(),(0,0,3840,2160,1.5),"left"),False,1,"t")
        self.assertTrue(p.events[-1]["instant"])
        self.assertNotIn("append",[e["op"] for e in p.events])

    def test_stability_hides_on_first_change_and_expires(self):
        s=Stability()
        for i in range(40):
            s.observe(anchor(),1+i/100)
        self.assertEqual(s.current(1.39),anchor())
        s.observe(anchor(878),1.4)
        self.assertEqual(s.current(1.4),anchor())
        s.observe(anchor(880),1.41)
        self.assertIsNone(s.current(1.41))
        for i in range(40):
            s.observe(anchor(880),1.42+i/100)
        self.assertEqual(s.current(1.82),anchor(880))
        self.assertIsNone(s.current(1.94))
        for state in ["motion","inactive","minimized","other_page","bad_sample","unsettled","occluded"]:
            # Each scenario starts from an independently stable target, with
            # no inherited post-scroll cooldown from the preceding case.
            s=Stability()
            for i in range(42):
                s.observe(anchor(),2+i/100)
            self.assertIsNotNone(s.current(2.42))
            s.observe(dict(state=state),2.43)
            self.assertIsNone(s.current(2.43))

    def test_layout_keeps_panel_in_page_and_off_target(self):
        for width,height in [(1751,968),(3840,1907),(750,478),(1280,740),(1900,1000)]:
            for top in [207,181+height//2,181+height-51]:
                sample=anchor(top,width,height)
                chosen=layout(sample,(0,0,3840,2160,1.5),"left")
                self.assertIsNotNone(chosen,(width,height,top))
                box,(ax,ay),(fx,fy),limit,kind=chosen
                bw,bh=panel_size(kind)
                for factor in (.75,1,1.25,limit):
                    k=min(limit,factor)
                    l,t=ax-bw*k*fx,ay-bh*k*fy
                    r,b=l+bw*k,t+bh*k
                    self.assertTrue(l>=11/1.5 and t>=181/1.5 and
                        r<=(11+width)/1.5 and b<=(181+height)/1.5)
                    x,y,w,h=box
                    self.assertTrue(r<x-8 or l>x+w+8 or b<y-8 or t>y+h+8)

    def test_guide_recovers_from_offscreen_and_never_claims_download(self):
        guide=json.loads((HERE/"desktop-guide.json").read_text(encoding="utf8"))["guide"]
        self.assertEqual(evaluate(guide,"assets","choose")["event"],"recovery")
        self.assertEqual(evaluate(guide,"choose","assets")["status"],"active")

    @patch("desktop_guide.time.sleep",lambda _:None)
    def test_native_font_metrics_and_absolute_zoom(self):
        config=json.loads((HERE/"desktop-guide.json").read_text(encoding="utf8"))
        results=[]
        for ratio in (1,1.25,1.5,2):
            p=Packets()
            p.send("open",protocol="guidekit.ink.v1",surface=dict(id="test",scale=1,theme="light",
                   device_pixel_ratio=ratio,clip=dict(x=0,y=0,width=880,height=500)))
            for i,step in enumerate(config["guide"]["steps"]):
                name=step["id"]
                note=config["notes"][name]
                for kind,style in [("scroll","h"),("scroll","t"),("compact","h"),("compact","t")]:
                    hand=Hand(p,lambda: True,note.get("dark",False))
                    hand.draw(name,i+1,5,step["instruction"],note,
                              (None,(440,250),(.5,.5),1.75,kind),False,1,style)
                    for scale in (1.25,.75,1.5,1):
                        p.send("resize",id="lesson",factor=scale)
                    p.send("clear")
            commands=b"".join((json.dumps(e)+"\n").encode() for e in p.events)
            core=subprocess.run([EXE.with_name("guidekit.exe"),"stream"],input=commands,
                                capture_output=True,check=True,timeout=10)
            render=subprocess.run([EXE,"--measure-boards"],input=core.stdout,capture_output=True,
                                  check=True,timeout=15)
            replies=[json.loads(raw) for raw in render.stdout.splitlines()]
            self.assertEqual(len(replies),100)
            for j in range(0,len(replies),5):
                base=replies[j]
                self.assertEqual(base,replies[j+4])
                for board in replies[j:j+5]:
                    self.assertFalse(board["clipped"],(ratio,j,board))
                    last=board["y"]
                    for a,b in zip(base["lines"],board["lines"]):
                        self.assertGreater(b["y"]-last,2*ratio*board["factor"],(j,b))
                        last=b["y"]+b["height"]
                        for key in ("width","height"):
                            self.assertAlmostEqual(a[key]*board["factor"],b[key],delta=.01)
                        for key in ("x","y"):
                            self.assertAlmostEqual((a[key]-base[key])*board["factor"],
                                                   b[key]-board[key],delta=.01)
            sample=replies[80]
            results.append(dict(dpr=ratio,boards=len(replies),
                hand_heights=[round(row["height"],2) for row in sample["lines"]],
                typed_heights=[round(row["height"],2) for row in replies[85]["lines"]],
                fonts=[row["family"] for row in sample["lines"]]))
        print(json.dumps(results,ensure_ascii=False))


if __name__=="__main__":
    unittest.main()
