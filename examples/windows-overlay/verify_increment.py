"""Rebuild in a new target directory and run only non-presenting checks."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from verify_process import inspect_self, run_logged, save, sha, utc
from verify_faults import CASES

HERE=Path(__file__).resolve().parent
REPO=HERE.parents[1]


def source_snapshot():
    paths=subprocess.check_output(["git","--no-optional-locks","ls-files","--cached","--others",
                                   "--exclude-standard","-z"]).rstrip(b"\0").split(b"\0")
    entries=[]
    for raw in sorted(set(paths)):
        name=raw.decode("utf8")
        f=REPO/name
        entries.append(dict(path=name,size=f.stat().st_size,sha256=sha(f)))
    blob=json.dumps(entries,sort_keys=True,ensure_ascii=False,separators=(",",":")).encode("utf8")
    return dict(utc=utc(),tree_sha256=hashlib.sha256(blob).hexdigest(),files=entries)


def read(path):
    return json.loads(path.read_text(encoding="utf8"))


def suite(out,target):
    if sys.flags.optimize or Path.cwd()!=REPO:
        raise RuntimeError("Use Python without -O at the repository root")
    if not target.is_relative_to(REPO/"target") or target.exists() or out.exists():
        raise ValueError("Choose unused output and target directories under the expected roots")
    out.mkdir(parents=True)
    binary=target/"debug"
    run=lambda label,args,**kw:run_logged(out/"commands"/label,args,**kw)
    ps=shutil.which("pwsh.exe")
    if not ps:
        raise RuntimeError("PowerShell 7 is required to record the build plan")
    started=utc()
    snapshot=source_snapshot()
    save(out/"input.json",snapshot)
    save(out/"runner.json",dict(pid=inspect_self(),args=sys.argv,cwd=str(REPO),
        windows=sys.getwindowsversion().build,python=sys.version,started=started))
    shell=[ps,"-NoLogo","-NoProfile","-NonInteractive"]
    run("pwsh-version",[ps,"-NoProfile","-Version"])
    run("python-version",[sys.executable,"-VV"])
    run("git-version",[shutil.which("git.exe"),"--version"])
    for tool in ("rustc","cargo"):
        run(tool+"-version",[shutil.which(tool+".exe"),"-Vv"])
    plan=json.loads(run("build-plan",shell+["-File",HERE/"build.ps1","-TargetDir",target,"-PlanOnly"]))
    assert Path(plan["cwd"])==REPO
    steps=plan["steps"]
    compiler=Path(steps[1]["executable"])
    run("compiler-version",[compiler,"/help"])
    run("versions",shell+["-Command",
        "$p=Join-Path $env:WINDIR 'Microsoft.NET\\Framework64\\v4.0.30319\\csc.exe';"
        "[ordered]@{compiler=(Get-Item $p).VersionInfo.FileVersion;"
        "framework_release=(Get-ItemProperty 'HKLM:\\SOFTWARE\\Microsoft\\NET Framework Setup\\NDP\\v4\\Full').Release;"
        "os=[Environment]::OSVersion.VersionString;architecture=$env:PROCESSOR_ARCHITECTURE;"
        "powershell=$PSVersionTable.PSVersion.ToString()}|ConvertTo-Json"])
    refs={str(compiler):sha(compiler)}
    for path in (compiler.with_suffix(".rsp"),compiler.parent/"mscorlib.dll"):
        if path.exists():
            refs[str(path)]=sha(path)
    for step in steps[1:]:
        for arg in step["arguments"]:
            if arg.startswith("/r:"):
                ref=compiler.parent/arg[3:]
                if ref.exists():
                    refs[str(ref)]=sha(ref)
    save(out/"compiler-files.json",refs)
    artifacts={}
    for step in steps:
        name=step["name"]
        dest=Path(step["output"])
        assert not dest.exists() and dest.parent==binary
        run("build-"+name,[step["executable"],*step["arguments"]],timeout=180)
        artifacts[dest.name]=dict(path=str(dest),sha256=sha(dest),size=dest.stat().st_size,
                                  last_write_ns=dest.stat().st_mtime_ns,recorded_utc=utc())
    for entry in plan["assets"]:
        src=Path(entry["source"])
        dest=Path(entry["destination"])
        assert src.parent==HERE and dest.parent==binary and not dest.exists()
        shutil.copyfile(src,dest)
        assert sha(src)==sha(dest)
        artifacts[dest.name]=dict(path=str(dest),source=str(src),sha256=sha(dest),size=dest.stat().st_size,
                                  last_write_ns=dest.stat().st_mtime_ns,recorded_utc=utc())
    save(out/"artifacts.json",artifacts)
    print("Built",list(artifacts),flush=True)

    def check_unchanged():
        for meta in artifacts.values():
            file=Path(meta["path"])
            if file.stat().st_mtime_ns!=meta["last_write_ns"] or sha(file)!=meta["sha256"]:
                raise RuntimeError("Artifact changed: "+file.name)
    def confirm(identity):
        path=Path(identity.get("path",identity.get("exe")))
        assert path.parent==binary and identity["sha256"]==artifacts[path.name]["sha256"],identity

    # Cargo test uses a separate target. It must never replace the host's CLI.
    cargo=steps[0]["executable"]
    scratch=target/"rust-checks"
    run("format",[cargo,"fmt","--all","--","--check"])
    run("clippy",[cargo,"clippy","--locked","--offline","--target-dir",scratch,"--all-targets","--","-D","warnings"])
    run("rust-tests",[cargo,"test","--offline","--locked","--target-dir",scratch])
    run("diff-check",[shutil.which("git.exe"),"--no-optional-locks","diff","--check"])
    check_unchanged()
    run("capabilities",[binary/"guidekit.exe","capabilities"])
    for mode in ("render","mark"):
        data=read(REPO/"fixtures/presentation-drag-preview.json" if mode=="render" else
                  REPO/"examples/agent-mark/request.json")
        for name,gen in (("old",4),("equal",5),("fresh",6)):
            for clear in (False,True):
                req=dict(data,current_generation=5,generation=gen)
                if clear:
                    if mode=="render": req["cancel_reason"]="stop"
                    else: req.update(operation="clear",reason="stop")
                label=mode+"-"+name+("-cancel" if clear else "-show")
                got=json.loads(run(label,[binary/"guidekit.exe",mode],stdin=json.dumps(req).encode()))
                expected=("cleared" if gen>=5 or mode=="mark" else "stale") if clear else (
                    "rendered" if gen>5 or (gen==5 and mode=="render") else "stale")
                assert got["status"]==expected
                assert got["generation"]==max(5,gen)+(expected=="cleared")
    run("queue-check",[binary/"GuideKitOverlay.exe","--verify-batches"])
    check_unchanged()

    summary=[]
    for case in ("regressions",*CASES):
        case_folder=out/"sessions"/case
        case_folder.parent.mkdir(exist_ok=True)
        check_unchanged()
        run("run-"+case,[sys.executable,"-B","-X","utf8",HERE/"verify_faults.py",
                          case,case_folder,binary],timeout=50)
        for result in case_folder.glob("*/result.json"):
            p=read(result)
            confirm(p["initial"])
            confirm(p["final"])
            assert p["final"]["ended"] and p["final"]["created"]==p["initial"]["created"]
        if case!="regressions":
            data=read(case_folder/"case.json")
            confirm(data["rust"])
            assert data["callback_setup"]=="3/3"
            assert all(p["control_visible"] is False and not p["ink_visible"] for p in data["offscreen"])
            summary.append(data)
        check_unchanged()
        print("PASS",case,flush=True)
    save(out/"cases.json",summary)
    native=out/"native"
    native.mkdir()
    n=0
    for file in sorted(binary.glob("overlay-*.jsonl")):
        events=[json.loads(line) for line in file.read_text(encoding="utf8").splitlines()]
        assert not any(r["action"] in ("error","visible","wheel_subscription","wheel_hide") for r in events)
        if events[0]["action"]=="headless_start":
            n+=1
            assert not events[0]["data"]["control_visible"]
            confirm(events[0]["data"]["identity"])
            assert events[-1]["data"]["panel_gone"]
            launched=next(e["data"]["identity"] for e in events if e["action"]=="stream_cli")
            ended=next(e["data"] for e in events if e["action"]=="stream_closed")
            confirm(launched)
            assert ended["code"]==0 and not ended["forced"] and launched["pid"]==ended["cli_pid"]
            assert all(w["joined"] and not w["alive"] for w in ended["workers"])
        else:
            assert len(events)==1 and events[0]["action"]=="verified_batches"
        shutil.copyfile(file,native/file.name)
    assert n==len(CASES)+4
    check_unchanged()
    after=source_snapshot()
    save(out/"input-after.json",after)
    assert after["files"]==snapshot["files"]
    save(out/"verified.json",dict(start=started,finish=utc(),verified_artifacts=artifacts,
        headless_streams=n,cases=len(summary),source=snapshot["tree_sha256"],same_source=True,
        binary_hash_and_mtime_unchanged=True,all_commands_passed=True))
    print("PASS identity, input tree, and offscreen checks",flush=True)


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--out",type=Path,required=True)
    parser.add_argument("--target",type=Path,required=True)
    args=parser.parse_args()
    suite(args.out.resolve(),args.target.resolve())
