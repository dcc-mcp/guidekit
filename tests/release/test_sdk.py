"""Release guards run without a registry token or a network connection."""

import hashlib
import io
import json
import tarfile
import tempfile
import unittest
import urllib.error
from pathlib import Path
from unittest.mock import patch

from scripts.check_sdk import ROOT, registry_status, validate_version, verify_archive


class SDKReleaseTests(unittest.TestCase):
    def test_release_please_manages_only_the_root_rust_package(self):
        config = json.loads((ROOT / "release-please-config.json").read_text("utf-8"))
        self.assertEqual(list(config["packages"]), ["."])
        root = config["packages"]["."]
        self.assertEqual(root["release-type"], "rust")
        self.assertEqual(root["package-name"], "guidekit")
        self.assertFalse(root["include-component-in-tag"])
        self.assertTrue(root["include-v-in-tag"])
        self.assertTrue(root["draft"])
        self.assertTrue(root["force-tag-creation"])
        self.assertNotIn("release-as", root)

    def test_bootstrap_manifest_is_allowed_only_before_tagging(self):
        package = {"name": "guidekit", "version": "0.1.0"}
        self.assertEqual(validate_version(package, {}, None), "0.1.0")
        with self.assertRaises(ValueError):
            validate_version(package, {}, "v0.1.0")

    def test_version_must_agree_across_tag_manifest_and_crate(self):
        package = {"name": "guidekit", "version": "0.4.2"}
        manifest = {".": "0.4.2"}
        self.assertEqual(validate_version(package, manifest, "v0.4.2"), "0.4.2")
        for tag in ("", "0.4.2", "v0.4.3", "guidekit-v0.4.2"):
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                validate_version(package, manifest, tag)
        with self.assertRaises(ValueError):
            validate_version(package, {".": "0.1.0"}, None)

    def test_archive_rejects_desktop_media_and_missing_sources(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "guidekit-0.1.0.crate"
            files = ["Cargo.toml", "Cargo.lock", "LICENSE", "src/lib.rs", "src/main.rs"]

            def write(entries):
                with tarfile.open(path, "w:gz") as archive:
                    for name in entries:
                        archive.addfile(tarfile.TarInfo(f"{path.stem}/{name}"))

            write(files)
            verify_archive(path)
            for extra in ("desktop/build.rs", "guidekit.EXE", "docs/video.mp4"):
                write(files + [extra])
                with self.subTest(extra=extra), self.assertRaises(ValueError):
                    verify_archive(path)
            write(files[1:])
            with self.assertRaises(ValueError):
                verify_archive(path)

    @patch("scripts.check_sdk.urllib.request.urlopen")
    def test_retry_matches_published_bytes_and_rejects_yanked_or_different_versions(self, fetch):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "guidekit-0.1.0.crate"
            path.write_bytes(b"sample")
            item = {"crate": "guidekit", "num": "0.1.0", "yanked": False,
                    "checksum": hashlib.sha256(path.read_bytes()).hexdigest()}

            def reply(**override):
                return io.BytesIO(json.dumps({"version": {**item, **override}}).encode())

            fetch.return_value = reply()
            self.assertEqual(registry_status(path, "0.1.0"), "identical")
            for change in ({"yanked": True}, {"checksum": "0" * 64}, {"num": "0.1.1"}):
                fetch.return_value = reply(**change)
                with self.subTest(change=change), self.assertRaises(ValueError):
                    registry_status(path, "0.1.0")

    @patch("scripts.check_sdk.urllib.request.urlopen")
    def test_only_not_found_allows_a_new_upload(self, fetch):
        for status in (403, 429, 503, 404):
            fetch.side_effect = urllib.error.HTTPError("url", status, "failure", {}, None)
            if status == 404:
                self.assertEqual(registry_status(Path("unused"), "0.1.0"), "missing")
            else:
                with self.subTest(status=status), self.assertRaises(urllib.error.HTTPError):
                    registry_status(Path("unused"), "0.1.0")
