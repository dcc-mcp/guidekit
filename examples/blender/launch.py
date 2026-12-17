import argparse
import os
from pathlib import Path
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--verify", action="store_true")
    parser.add_argument("--static", action="store_true")
    parser.add_argument("--verify-voice", action="store_true")
    args = parser.parse_args()
    args.verify = args.verify or args.verify_voice
    exe = Path(os.getenv("DCC_BUDDY_BLENDER") or
               r"C:\Program Files\Blender Foundation\Blender 5.1\blender.exe")
    if not exe.is_file():
        raise SystemExit("Set DCC_BUDDY_BLENDER to the full Blender executable path.")
    with tempfile.TemporaryDirectory(prefix="dcc-buddy-") as folder:
        env = dict(os.environ, BLENDER_USER_CONFIG=folder, DCC_BUDDY_SESSION=folder)
        cmd = [str(exe), "--factory-startup", "--disable-autoexec"]
        if args.verify:
            cmd.append("--background")
        cmd.extend(["--python-exit-code", "1", "--python", str(HERE / "lesson.py"), "--"])
        if args.verify:
            cmd.append("--verify")
        if args.verify_voice:
            cmd.append("--verify-voice")
        if args.static:
            cmd.append("--static")
        with subprocess.Popen(cmd, env=env) as process:
            print("DCC Buddy | Blender PID", process.pid, flush=True)
            return process.wait()


if __name__ == "__main__":
    raise SystemExit(main())
