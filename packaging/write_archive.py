"""Write a release archive with stable entry metadata."""

import argparse
import gzip
import hashlib
import shutil
import stat
import tarfile
import tempfile
from datetime import datetime, timezone
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo


def entries(root):
    yield root
    yield from sorted(root.rglob("*"), key=lambda path: path.relative_to(root).as_posix())


def entry_mode(path):
    mode = path.lstat().st_mode
    if stat.S_ISDIR(mode):
        return stat.S_IFDIR | 0o755
    if stat.S_ISREG(mode):
        return stat.S_IFREG | (0o755 if mode & 0o111 else 0o644)
    raise ValueError(f"Unsupported release archive entry: {path}")


def write_tar(root, output, epoch):
    with gzip.GzipFile(fileobj=output, filename="", mode="wb", mtime=epoch) as compressed:
        with tarfile.open(fileobj=compressed, mode="w|") as archive:
            for path in entries(root):
                info = tarfile.TarInfo(path.relative_to(root.parent).as_posix())
                mode = entry_mode(path)
                info.mode = stat.S_IMODE(mode)
                info.mtime = epoch
                if stat.S_ISDIR(mode):
                    info.type = tarfile.DIRTYPE
                    archive.addfile(info)
                else:
                    info.size = path.stat().st_size
                    with path.open("rb") as file:
                        archive.addfile(info, file)


def write_zip(root, output, epoch):
    # ZIP timestamps use two-second precision and start on 1 January 1980.
    date = datetime.fromtimestamp(max(epoch, 315532800), timezone.utc).timetuple()[:6]
    with ZipFile(output, "w") as archive:
        for path in entries(root):
            mode = entry_mode(path)
            name = path.relative_to(root.parent).as_posix()
            if stat.S_ISDIR(mode):
                info = ZipInfo(f"{name}/", date)
                info.create_system = 3
                info.external_attr = (mode << 16) | 0x10
                archive.writestr(info, b"")
            else:
                info = ZipInfo(name, date)
                info.create_system = 3
                info.external_attr = mode << 16
                info.compress_type = ZIP_DEFLATED
                info.file_size = path.stat().st_size
                with path.open("rb") as file, archive.open(info, "w") as member:
                    shutil.copyfileobj(file, member)


def write_archive(root, output, epoch):
    writer = write_zip if output.suffix == ".zip" else write_tar
    with tempfile.TemporaryDirectory(dir=output.parent) as stage:
        staged_archive = Path(stage) / output.name
        with staged_archive.open("wb") as file:
            writer(root, file, epoch)
        with staged_archive.open("rb") as file:
            digest = hashlib.file_digest(file, "sha256").hexdigest()
        checksum = output.with_name(f"{output.name}.sha256")
        staged_checksum = Path(stage) / checksum.name
        staged_checksum.write_bytes(f"{digest}  {output.name}\n".encode("utf-8"))
        staged_archive.replace(output)
        staged_checksum.replace(checksum)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("epoch", type=int)
    args = parser.parse_args()
    write_archive(args.root, args.output, args.epoch)


if __name__ == "__main__":
    main()
