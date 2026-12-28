"""Local verification support. Observe only processes spawned by this test.

GetProcessTimes and GetExitCodeProcess use the Popen handle retained at
creation. A later search by numerical PID cannot establish identity.
"""
import ctypes as ct
from ctypes import wintypes as wt
from datetime import datetime, timezone, timedelta
import hashlib
import json
from pathlib import Path
import subprocess
import sys

kernel = ct.WinDLL("kernel32", use_last_error=True)
times = kernel.GetProcessTimes
times.argtypes = [wt.HANDLE]+[ct.POINTER(wt.FILETIME)]*4
times.restype = wt.BOOL
image = kernel.QueryFullProcessImageNameW
image.argtypes = [wt.HANDLE,wt.DWORD,wt.LPWSTR,ct.POINTER(wt.DWORD)]
image.restype = wt.BOOL
exitcode = kernel.GetExitCodeProcess
exitcode.argtypes = [wt.HANDLE,ct.POINTER(wt.DWORD)]
exitcode.restype = wt.BOOL
wait = kernel.WaitForSingleObject
wait.argtypes = [wt.HANDLE,wt.DWORD]
wait.restype = wt.DWORD


def utc():
    return datetime.now(timezone.utc).isoformat(timespec="microseconds")


def sha(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream,"sha256").hexdigest()


def save(path, value):
    with Path(path).open("x",encoding="utf-8") as output:
        json.dump(value,output,ensure_ascii=False,indent=2)


def stamp(filetime):
    ticks = (filetime.dwHighDateTime<<32)|filetime.dwLowDateTime
    if ticks == 0:
        return None
    date = datetime(1601,1,1,tzinfo=timezone.utc)+timedelta(microseconds=ticks//10)
    return dict(filetime_100ns=ticks,utc=date.isoformat(timespec="microseconds"))


def inspect_handle(handle,pid,fallback=None):
    created,ended,cpu,user=[wt.FILETIME() for _ in range(4)]
    if not times(handle,ct.byref(created),ct.byref(ended),ct.byref(cpu),ct.byref(user)):
        raise ct.WinError(ct.get_last_error())
    path=ct.create_unicode_buffer(32768)
    size=wt.DWORD(len(path))
    code=wt.DWORD()
    if image(handle,0,path,ct.byref(size)):
        name,source=path.value,"QueryFullProcessImageNameW"
    elif fallback is not None and wait(handle,0)==0:
        name,source=str(fallback),"retained launch path (exited)"
    else:
        raise ct.WinError(ct.get_last_error())
    if not exitcode(handle,ct.byref(code)):
        raise ct.WinError(ct.get_last_error())
    done=wait(handle,0)==0
    return dict(pid=pid,created=stamp(created),ended=stamp(ended),signalled=done,
                exit_code=code.value if done else None,exe=name,image_source=source,sha256=sha(name),read_utc=utc())


def inspect_child(child):
    return inspect_handle(int(child._handle),child.pid,Path(child.args[0]).resolve())


def inspect_self():
    import os
    return inspect_handle(wt.HANDLE(-1),os.getpid())


def run_logged(folder,args,*,stdin=None,timeout=90,check=True):
    """Create a fresh evidence folder, including byte-exact stdout and stderr."""
    folder=Path(folder)
    folder.mkdir(parents=True,exist_ok=False)
    argv=list(map(str,args))
    path=Path(argv[0]).resolve(strict=True)
    start=utc()
    spec=dict(cwd=str(Path.cwd()),argv=argv,windows_command=subprocess.list2cmdline(argv),
              requested_utc=start,sha256_before=sha(path),timeout_s=timeout)
    save(folder/"command.json",spec)
    if stdin is not None:
        (folder/"stdin.bin").write_bytes(stdin)
    with (folder/"stdout.bin").open("xb") as out,(folder/"stderr.bin").open("xb") as err:
        child=subprocess.Popen(argv,stdin=subprocess.DEVNULL if stdin is None else subprocess.PIPE,
                               stdout=out,stderr=err,creationflags=subprocess.CREATE_NO_WINDOW)
        timed_out=False
        try:
            identity=inspect_child(child)
            child.communicate(stdin,timeout=timeout)
        except subprocess.TimeoutExpired:
            timed_out=True
            child.terminate()
            child.wait(timeout=3)
        finally:
            if child.poll() is None:
                child.terminate()
                child.wait(timeout=3)
        final=inspect_child(child)
    result=dict(initial=identity,final=final,returncode=child.returncode,timed_out=timed_out,
                stdout_sha256=sha(folder/"stdout.bin"),stderr_sha256=sha(folder/"stderr.bin"))
    save(folder/"result.json",result)
    if (not final["signalled"] or not final["ended"] or final["created"]!=identity["created"] or
            final["sha256"]!=identity["sha256"] or final["sha256"]!=spec["sha256_before"] or
            not path.samefile(final["exe"]) or final["exit_code"]!=child.returncode or timed_out or
            (check and child.returncode!=0)):
        raise RuntimeError(f"Command failed or identity mismatch at {folder} (exit {child.returncode})")
    return (folder/"stdout.bin").read_bytes()
