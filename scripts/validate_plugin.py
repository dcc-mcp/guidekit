"""Validate GuideKit Agent Plugin manifests, SKILL.md budgets, links, and launcher."""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PLUGIN_DIR = ROOT / "plugins" / "guidekit"


def parse_frontmatter(path: Path) -> tuple[dict[str, str], str]:
    text = path.read_text(encoding="utf-8")
    m = re.match(r"^---\r?\n(.*?)\r?\n---\r?\n(.*)$", text, flags=re.DOTALL)
    if not m:
        raise ValueError(f"{path}: missing YAML frontmatter")
    fm: dict[str, str] = {}
    cur_key: str | None = None
    for line in m.group(1).splitlines():
        if re.match(r"^[A-Za-z0-9_-]+:", line):
            k, v = line.split(":", 1)
            cur_key = k.strip()
            fm[cur_key] = v.strip().lstrip(">-").strip()
        elif cur_key and line.startswith((" ", "\t")):
            fm[cur_key] = (fm[cur_key] + " " + line.strip()).strip()
    return fm, m.group(2)


def main() -> int:
    manifests = [
        PLUGIN_DIR / "plugin.json",
        PLUGIN_DIR / ".claude-plugin" / "plugin.json",
        PLUGIN_DIR / ".codex-plugin" / "plugin.json",
        PLUGIN_DIR / ".codebuddy-plugin" / "plugin.json",
    ]
    versions: set[str] = set()
    for mf in manifests:
        if not mf.is_file():
            raise SystemExit(f"missing manifest: {mf}")
        data = json.loads(mf.read_text(encoding="utf-8"))
        if data.get("name") != "guidekit":
            raise SystemExit(f"{mf}: unexpected plugin name {data.get('name')!r}")
        versions.add(str(data.get("version")))
        for sk in data.get("skills", []):
            sk_dir = (PLUGIN_DIR / sk).resolve()
            if not (sk_dir / "SKILL.md").is_file():
                raise SystemExit(f"{mf}: skill path missing SKILL.md: {sk_dir}")
    if len(versions) != 1:
        raise SystemExit(f"mismatched manifest versions: {versions}")

    icon = PLUGIN_DIR / "assets" / "icon.svg"
    if not icon.is_file():
        raise SystemExit(f"missing icon: {icon}")

    skills = sorted((PLUGIN_DIR / "skills").glob("*/SKILL.md"))
    if len(skills) < 2:
        raise SystemExit(f"expected at least 2 skills, found {len(skills)}")

    for skill_md in skills:
        lines = skill_md.read_text(encoding="utf-8").splitlines()
        if len(lines) > 100:
            raise SystemExit(f"{skill_md}: {len(lines)} lines exceeds 100-line SKILL.md budget")
        fm, body = parse_frontmatter(skill_md)
        if fm.get("name") != skill_md.parent.name:
            raise SystemExit(f"{skill_md}: frontmatter name {fm.get('name')!r} != dir {skill_md.parent.name!r}")
        desc = fm.get("description", "")
        if "Use when" not in desc or len(desc) > 1024:
            raise SystemExit(f"{skill_md}: description must contain 'Use when' and be <= 1024 chars")
        for target in re.findall(r"\[[^\]]+\]\(([^)]+)\)", body):
            if target.startswith(("http://", "https://", "#")):
                continue
            ref = (skill_md.parent / target).resolve()
            if not ref.is_file():
                raise SystemExit(f"{skill_md}: broken relative link {target!r}")

    launcher = PLUGIN_DIR / "skills" / "guidekit-mark" / "scripts" / "guidekit.py"
    proc = subprocess.run([sys.executable, str(launcher), "--help"], capture_output=True, text=True, check=False)
    if proc.returncode != 0 or "usage:" not in proc.stdout:
        raise SystemExit(f"launcher --help failed: {proc.returncode} {proc.stdout} {proc.stderr}")

    print(f"OK: validated {len(manifests)} manifests, {len(skills)} skills, and launcher script.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
