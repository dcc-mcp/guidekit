#!/usr/bin/env python3
"""Cross-platform pure-stdlib launcher for the GuideKit CLI."""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
from pathlib import Path


def resolve_binary(name: str = "guidekit") -> str | None:
    env_key = "GUIDEKIT_OVERLAY_BIN" if name == "guidekit-overlay" else "GUIDEKIT_BIN"
    env_val = os.environ.get(env_key)
    if env_val and Path(env_val).is_file():
        return env_val
    found = shutil.which(name)
    if found:
        return found
    exe = f"{name}.exe" if sys.platform == "win32" else name
    here = Path(__file__).resolve()
    for parent in [here.parents[4], here.parents[3], Path.cwd()]:
        for profile in ("release", "debug"):
            cand = parent / "target" / profile / exe
            if cand.is_file():
                return str(cand)
    return None


def main(argv: list[str]) -> int:
    if argv and argv[0] == "--help":
        print("usage: guidekit.py [--overlay] <guidekit args...>")
        return 0
    bin_name = "guidekit"
    if argv and argv[0] == "--overlay":
        bin_name = "guidekit-overlay"
        argv = argv[1:]
    exe = resolve_binary(bin_name)
    if not exe:
        sys.stderr.write(
            f"{bin_name} binary not found. Build with `cargo build --release` "
            f"(or set GUIDEKIT_BIN / GUIDEKIT_OVERLAY_BIN).\n"
        )
        return 127
    proc = subprocess.run([exe, *argv], check=False)
    return proc.returncode


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
