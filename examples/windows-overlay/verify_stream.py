"""Windows regression: commit lettering, paint across it, roll back, clear mid-stroke."""
import json

from stream_client import Sender, log, point, screen


def main():
    x,y,_,_,dpr=screen()
    probes=[]
    for i in range(0,62,3):
        probes.extend(["--probe",str(x+round((102+i)*dpr)),str(y+round(455*dpr))])
    s=Sender(["--seconds","12","--controls-left",*probes])
    try:
        s.send("open",protocol="guidekit.ink.v1",surface=dict(id="text",scale=1,theme="light",
               clip=dict(x=75.5,y=365.5,width=392,height=180)))
        letter=s.send("write",text="手写",position=point(100,425),font_size=64,color="#14569C")
        assert not letter["lettering"]["clipped"] and letter["runs"]==1
        stroke=dict(id="over",width=18,color="#EE4736",points=[point(90,455),point(260,455)])
        s.send("begin",**stroke)
        s.send("append",id="over",points=[point(280,460)])
        cancel=s.send("cancel",id="over")
        assert cancel["runs"]==1 and cancel["strokes"]==0 and cancel["visible"]
        s.send("begin",**stroke)
        clear=s.send("clear")
        assert not clear["visible"] and not clear["active"] and not clear["runs"]
        s.send("append",stale=True,id="over",points=[point(300,455)])
        s.send("begin",**stroke)
        assert not s.send("cancel",id="over")["visible"]
        paint=s.send("paint",strokes=[
            dict(color="#735ABE",width=15,**{"from":point(90,455),"to":point(260,455)}),
            dict(color="#13733C",width=11,**{"from":point(142,455),"to":point(142,455)})])
        assert paint["strokes"]==2
        s.send("begin",**stroke)
        assert s.send("cancel",id="over")["strokes"]==2
        s.send("clear")
        s.send("write",text="Test",position=point(110,425),font_size=38,color="#163A61")
        s.send("paint",strokes=[{"from":point(90,455),"to":point(260,455),"width":12,"color":"#204378"}])
        board=dict(id="retained",anchor=point(135,455),pivot=point(.5,.5),
                   width=80,height=94,radius=5,background="#FFF9E8",border="#274282",
                   lines=[dict(text="字 Hi",position=point(8,8),font_size=17,color="#222222")])
        s.send("panel",board=board,factor=1)
        s.send("resize",id="retained",factor=.5)
        s.send("resize",id="retained",factor=1.25)
        s.send("clear")
    finally:
        s.finish()
    groups={}
    rows=[json.loads(line) for line in log(s.p.pid).read_text(encoding="utf8").splitlines()]
    for row in rows:
        if row["action"]=="stream_probe":
            p=row["data"]
            groups.setdefault(p["seq"],{})[p["X"]]=(p["alpha"],p["rgb"])
    ink=sum(alpha>0 for alpha,_ in groups[2].values())
    assert 0<ink<len(groups[2]), groups[2]
    assert all(v==(255,"EE4736") for v in groups[3].values())
    assert groups[2]==groups[5]
    assert all(a==0 for a,_ in groups[7].values())
    assert {rgb for alpha,rgb in groups[12].values() if alpha==255}=={"735ABE","13733C"}
    assert all(a==0 for a,_ in groups[13].values())
    left=min(groups[16])
    assert groups[16][left]==(255,"FFF9E8")
    assert groups[17][left]==(255,"204378")
    assert groups[18][left]==(255,"FFF9E8")
    assert all(a==0 for a,_ in groups[19].values())
    assert rows[-1]["data"]["panel_gone"]
    print(json.dumps(dict(pid=s.p.pid, probes=len(groups[2]),letter_pixels=ink,
              exact_restore=True,clear_mid_stroke=True,cancel_only_stroke=True,zoom_restores_backing=True,
              font=letter["lettering"]["family"],clean_exit=True),ensure_ascii=False))


if __name__=="__main__":
    main()
