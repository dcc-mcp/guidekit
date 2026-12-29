"""Build the publishable SDK, or compare it with an existing crates.io version."""

import argparse
import hashlib
import json
import re
import subprocess
import tarfile
import tomllib
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PACKAGE = "guidekit"


def validate_version(package, manifest, tag):
    version = package["version"]
    if package["name"] != PACKAGE or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Expected the guidekit package with a stable version")
    # No previous release exists at bootstrap. Every tag needs a populated manifest.
    if manifest != {".": version} and not (tag is None and manifest == {}):
        raise ValueError("Release manifest does not match the root crate")
    if tag is not None and tag != f"v{version}":
        raise ValueError("Tag does not match the root crate")
    return version


def registry_status(archive, version):
    request = urllib.request.Request(
        f"https://crates.io/api/v1/crates/{PACKAGE}/{version}",
        headers={"User-Agent": "GuideKit release (https://github.com/dcc-mcp/guidekit)"},
    )
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            published = json.load(response)["version"]
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return "missing"
        raise
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    if (published["crate"] != PACKAGE or published["num"] != version
            or published["yanked"] or published["checksum"] != digest):
        raise ValueError("Existing registry version is yanked or differs from the built crate")
    return "identical"


def verify_archive(archive):
    prefix = archive.stem + "/"
    with tarfile.open(archive, "r:gz") as contents:
        files = {entry.name.removeprefix(prefix) for entry in contents if entry.isfile()}
    required = {"Cargo.toml", "Cargo.lock", "LICENSE", "src/lib.rs", "src/main.rs"}
    if not required <= files:
        raise ValueError(f"Missing SDK files: {sorted(required - files)}")
    unexpected = [name for name in files if name.startswith(("desktop/", "target/"))
                  or Path(name).suffix.lower() in {".exe", ".dll", ".msi", ".mp4", ".jpg", ".webm"}]
    if unexpected:
        raise ValueError(f"Unexpected desktop or media files: {unexpected}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    options = parser.add_mutually_exclusive_group()
    options.add_argument("--tag", help="Require a matching SDK tag and release manifest")
    options.add_argument("--registry", metavar="TAG", help="Compare the built archive for this tag")
    args = parser.parse_args()
    package = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]
    manifest = json.loads((ROOT / ".release-please-manifest.json").read_text(encoding="utf-8"))
    version = validate_version(package, manifest, args.registry if args.registry is not None else args.tag)
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT
    )
    out = Path(json.loads(metadata)["target_directory"]) / "package"
    archive = out / f"{PACKAGE}-{version}.crate"
    if args.registry is not None:
        verify_archive(archive)
        print(registry_status(archive, version))
        return

    subprocess.run(["cargo", "package", "--locked"], cwd=ROOT, check=True)
    verify_archive(archive)
    # Cargo has unpacked this archive for verification. Test the shipped sources
    # here so missing include_str! fixtures cannot be masked by the checkout.
    subprocess.run(["cargo", "test", "--locked"], cwd=out / archive.stem, check=True)


if __name__ == "__main__":
    main()
