"""Run both desktop packaging paths with synthetic files in an isolated checkout."""

import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from zipfile import ZipFile


GUIDES = {
    f"docs/alpha-testing/{guide}.md"
    for guide in ("README", "armada-i", "armada-ii", "fleet-operations", "native", "performance", "roots", "ui")
}
COMMON = GUIDES | {
    "README.md", "LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES.txt",
    "docs/MAINTENANCE.md", "tools/sta64_mcp.py", "docs/MCP.md", "docs/FO_PROFILE_DETECTION.md",
}
REVISION = "a" * 40


@unittest.skipUnless(sys.platform.startswith("linux"), "exercise Bash packaging on Linux")
class DesktopPackageTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="release fixture ")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        scripts = self.root / "packaging"
        scripts.mkdir()
        for script in ("package.sh", "write_archive.py"):
            shutil.copyfile(Path(__file__).with_name(script), scripts / script)
        for path in COMMON | {
            "assets/icons/STA64.png", "packaging/linux/sta64.desktop", "binary", "sta64-launcher", "sta64-launcher.exe", "sta64-maintenance", "sta64-maintenance.exe",
            "docs/alpha-testing/private.md", "assets/local.odf", "research/notes.md",
        }:
            file = self.root / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(path.encode())

    def package(self, platform):
        return subprocess.run(
            ["bash", "packaging/package.sh", platform, "x86_64", "binary", "qa", "out"],
            cwd=self.root, text=True, capture_output=True,
            env={**os.environ, "PYTHON": sys.executable, "SOURCE_DATE_EPOCH": "1796655574",
                 "STA64_PACKAGE_COMMIT": REVISION},
        )

    def test_desktop_artifacts_include_only_release_files(self):
        for platform in ("linux", "windows"):
            with self.subTest(platform=platform):
                result = self.package(platform)
                self.assertEqual(result.returncode, 0, result.stderr)
                path = Path(result.stdout.strip())
                digest = hashlib.sha256(path.read_bytes()).hexdigest()
                self.assertEqual(Path(f"{path}.sha256").read_text(), f"{digest}  {path.name}\n")
                root = f"sta64-qa-{platform}-x86_64/"
                expected = {root + name: name.encode() for name in COMMON}
                expected[root + "BUILD-COMMIT"] = (REVISION + "\n").encode()
                if platform == "linux":
                    expected[root + "sta64-maintenance"] = b"sta64-maintenance"
                    expected[root + "sta64-launcher"] = b"sta64-launcher"
                    expected[root + "sta64"] = b"binary"
                    expected[root + "sta64.desktop"] = b"packaging/linux/sta64.desktop"
                    expected[root + "sta64.png"] = b"assets/icons/STA64.png"
                    with tarfile.open(path) as archive:
                        self.assertTrue(archive.getmember(root + "sta64").mode & 0o111)
                        files = {m.name: archive.extractfile(m).read() for m in archive if m.isfile()}
                else:
                    expected[root + "sta64-maintenance.exe"] = b"sta64-maintenance.exe"
                    expected[root + "sta64-launcher.exe"] = b"sta64-launcher.exe"
                    expected[root + "sta64.exe"] = b"binary"
                    with ZipFile(path) as archive:
                        files = {m.filename: archive.read(m) for m in archive.infolist() if not m.is_dir()}
                self.assertEqual(files, expected)

    def test_windows_smoke_extracts_with_the_runner_python(self):
        result = self.package("windows")
        self.assertEqual(result.returncode, 0, result.stderr)
        dest = self.root / "fresh install"
        dest.mkdir()
        subprocess.run(
            [sys.executable, "-m", "zipfile", "-e", result.stdout.strip(), dest],
            cwd=self.root, check=True,
        )
        executables = list(dest.glob("sta64-*/sta64.exe"))
        self.assertEqual(len(executables), 1)
        self.assertEqual(executables[0].read_bytes(), b"binary")
        revision = executables[0].with_name("BUILD-COMMIT")
        self.assertEqual(revision.read_text().strip(), REVISION)

    def test_missing_tester_guide_blocks_packaging(self):
        (self.root / "docs/alpha-testing/README.md").unlink()
        result = self.package("windows")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("README.md", result.stderr)
        self.assertEqual(list((self.root / "out").iterdir()), [])
