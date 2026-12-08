import hashlib
import os
import stat
import tarfile
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

from write_archive import write_archive


class ReleaseArchiveTest(unittest.TestCase):
    def test_release_archives_repeat_across_staging_directories(self):
        epoch = 1796655574
        with tempfile.TemporaryDirectory() as temporary:
            work = Path(temporary)
            archives = work / "output"
            archives.mkdir()
            for suffix in ("zip", "tar.gz"):
                path = archives / f"release.{suffix}"
                results = []
                for name, mtime in (("first", epoch), ("second", epoch + 1000)):
                    root = work / name / "STA64"
                    root.mkdir(parents=True, exist_ok=True)
                    executable = root / "sta64"
                    executable.write_bytes(b"executable")
                    executable.chmod(0o751)
                    os.utime(executable, (mtime, mtime))
                    expected_mode = 0o755 if executable.stat().st_mode & 0o111 else 0o644
                    write_archive(root, path, epoch)
                    results.append(path.read_bytes())
                self.assertEqual(results[0], results[1])
                digest = hashlib.sha256(results[0]).hexdigest()
                self.assertEqual(
                    path.with_name(path.name + ".sha256").read_text(),
                    f"{digest}  {path.name}\n",
                )
                if suffix == "zip":
                    with ZipFile(path) as archive:
                        mode = archive.getinfo("STA64/sta64").external_attr >> 16
                        self.assertEqual(stat.S_IMODE(mode), expected_mode)
                        self.assertEqual(archive.read("STA64/sta64"), b"executable")
                else:
                    with tarfile.open(path) as archive:
                        member = archive.getmember("STA64/sta64")
                        self.assertEqual((member.uid, member.gid, member.mode), (0, 0, expected_mode))
                        self.assertEqual(member.mtime, epoch)
                        self.assertEqual(archive.extractfile(member).read(), b"executable")


if __name__ == "__main__":
    unittest.main()
