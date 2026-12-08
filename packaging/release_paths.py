"""Remap release source paths and check that the executable omits them."""

import argparse
import os
from pathlib import Path


def source_prefixes():
    roots = (
        (Path(os.environ["GITHUB_WORKSPACE"]), "sta64"),
        (Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")), "cargo"),
    )
    for path, replacement in roots:
        forms = (path, path.resolve())
        prefixes = {spelling for form in forms for spelling in (str(form), form.as_posix())}
        for prefix in sorted(prefixes):
            yield prefix, replacement


def configure():
    flags = [f"--remap-path-prefix={prefix}={replacement}" for prefix, replacement in source_prefixes()]
    encoded = "\x1f".join(flags)
    with Path(os.environ["GITHUB_ENV"]).open("a", encoding="utf-8") as env:
        env.write(f"CARGO_ENCODED_RUSTFLAGS={encoded}\n")


def check(executable):
    content = executable.read_bytes()
    for prefix, label in source_prefixes():
        if any(prefix.encode(encoding) in content for encoding in ("utf-8", "utf-16-le")):
            raise SystemExit(f"{executable.name} embeds an absolute {label} build path")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", type=Path, metavar="EXECUTABLE")
    args = parser.parse_args()
    if args.check is None:
        configure()
    else:
        check(args.check)


if __name__ == "__main__":
    main()
