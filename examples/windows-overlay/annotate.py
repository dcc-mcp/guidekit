"""Place a local handwritten note in a caller-supplied area of one monitor."""
import argparse
import json
import math
import re
import subprocess
import time
from pathlib import Path

from stream_client import EXE, THEME, Sender, curve_point, paced, point


def write_line(sender, item):
    """Reveal a line as CJK characters and Latin words using measured advances."""
    size = item["size"]
    x, y = item["at"]
    boxes = []
    for i, run in enumerate(re.findall(r"[a-zA-Z0-9]+(?:-[a-zA-Z0-9]+)*|.", item["text"])):
        if run.isspace():
            x += size*.23
            continue
        cjk = ord(run[0]) >= 0x2e80
        em = size if cjk or "latin_size" not in item else item["latin_size"]
        baseline = y+math.sin(i*1.72)*size*.024
        if not cjk:
            baseline += (size-em)*.49
        if run=="·":
            baseline += size*.42
        receipt = sender.send("write", position=point(x, baseline), text=run,
                              font_size=em, color=item["color"])
        box = receipt["lettering"]
        if box["clipped"]:
            raise ValueError(f"Insufficient space for {run!r}")
        boxes.append(box)
        x += max(box["width"]+size*.08, size*1.02 if cjk else 0)
        time.sleep(.066 if cjk else .105)
    return boxes


def pen(sender, item, name):
    keys = item["points"]
    sender.send("begin", id=name, points=[point(*keys[0])],
                color=item["color"], width=item["width"])
    if len(keys)>1:
        length = sum(math.dist(a,b) for a,b in zip(keys,keys[1:]))
        count = max(5, round(length/6.0))
        def sample(i):
            return point(*curve_point(keys,i*(len(keys)-1)/count))
        paced(sender,name,sample,count,THEME["rate"])
    sender.send("end",id=name)
    time.sleep(THEME["lift_ms"]/1000)


def annotate(config, seconds):
    placement = ["--controls-left"] if config.get("controls")=="left" else []
    sender = Sender(["--seconds",str(seconds),*placement])
    print("Host",sender.p.pid,flush=True)
    try:
        head = sender.send("open", protocol="guidekit.ink.v1",
                           surface=dict(id="note",theme="light",scale=1,clip=config["clip"]))
        summary = dict(pid=sender.p.pid, dpr=head["dpr"], lines=[])
        for index, item in enumerate(config["items"]):
            if item["kind"]=="line":
                boxes = write_line(sender,item)
                summary["lines"].append(dict(
                    text=item["text"], fonts=sorted({b["family"] for b in boxes}),
                    rect=[round(f,1) for f in (min(b["x"] for b in boxes),min(b["y"] for b in boxes),
                        max(b["x"]+b["width"] for b in boxes),max(b["y"]+b["height"] for b in boxes))]))
            elif item["kind"]=="pen":
                pen(sender,item,f"path.{index}")
            else:
                raise ValueError("Unsupported annotation item")
        end=sender.receipts[-1]
        assert all(a["status"]=="applied" for a in sender.receipts)
        summary.update(events=len(sender.receipts),strokes=end["strokes"],runs=end["runs"],
                       seconds=round(time.perf_counter()-sender.sent[0],3))
        EXE.with_name(f"note-{sender.p.pid}.json").write_text(
            json.dumps(dict(summary=summary,receipts=sender.receipts),ensure_ascii=False,indent=2),
            encoding="utf8")
        print(json.dumps(summary,ensure_ascii=False),flush=True)
        sender.p.wait(timeout=seconds+3)
    except (BrokenPipeError, EOFError):
        if sender.p.wait(timeout=3)!=0:
            raise
    finally:
        sender.finish()


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("file",type=Path)
    parser.add_argument("--seconds",type=int,default=600)
    args=parser.parse_args()
    annotate(json.loads(args.file.read_text(encoding="utf8")),args.seconds)
