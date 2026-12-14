"""Build stored update packages or sign an offline JSON catalogue with OpenSSL 3."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import zipfile


def package(directory, target, out):
    suffix = ".exe" if target.startswith("windows-") else ""
    out.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out, "x") as archive:
        for name in ("sta64", "sta64-maintenance"):
            entry = zipfile.ZipInfo(name + suffix)
            entry.external_attr = 0o100755 << 16
            archive.writestr(entry, (directory / entry.filename).read_bytes())
    print(json.dumps({"id":"sta64", "target":target, "sha256":hashlib.sha256(out.read_bytes()).hexdigest(),
                      "size":out.stat().st_size}))


def sign(catalogue, key, out):
    data = catalogue.read_bytes()
    for entry in json.loads(data):
        if not entry["url"].startswith("https://") or len(bytes.fromhex(entry["sha256"])) != 32:
            raise ValueError("Invalid package URL or digest")
    signature = subprocess.check_output(["openssl","pkeyutl","-sign","-rawin","-inkey",key,"-in",catalogue])
    if len(signature) != 64:
        raise ValueError("Expected Ed25519")
    with out.open("x") as result:
        json.dump({"payload":base64.b64encode(data).decode(), "signature":base64.b64encode(signature).decode()},result)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True)
    for command, args in [(package, ("directory","target","out")), (sign, ("catalogue","key","out"))]:
        sub = commands.add_parser(command.__name__)
        sub.set_defaults(run=command)
        for field in args:
            sub.add_argument(field, type=str if field == "target" else Path)
    values = vars(parser.parse_args())
    values.pop("run")(**values)
