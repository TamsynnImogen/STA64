#!/usr/bin/env python3
"""Changesets: one release note per change, collected into CHANGELOG.md at each release.

The files have the format of pnpm's changesets (`.changeset/README.md` explains how to write one):

    ---
    "sta64": minor
    ---

    What changed, in words a modder understands.

    python3 tools/changesets.py add --bump minor "Text"  # .changeset/<branch>.md for this branch
    python3 tools/changesets.py add --empty              # the change has nothing to tell users
    python3 tools/changesets.py check                    # validate every changeset (CI runs this)
    python3 tools/changesets.py status [--since REF]     # list the unreleased changesets; with --since,
                                                         # fail when nothing was added after REF
    python3 tools/changesets.py version 1.2.0-alpha.1    # move them into a new CHANGELOG.md section
    python3 tools/changesets.py notes 1.2.0-alpha.1      # print that section (the release workflow)
"""
import argparse
import datetime
import re
import subprocess
import sys
from pathlib import Path

from doc_fragments import NAME, branch_slug

ROOT = Path(__file__).resolve().parent.parent
CHANGESETS = ROOT / ".changeset"
CHANGELOG = ROOT / "CHANGELOG.md"
PACKAGE = "sta64"
HEADINGS = {"major": "Major changes", "minor": "Minor changes", "patch": "Patch changes"}
ENTRY = re.compile(r"""(["']?)([^"':]+)\1:\s*(\S+)""")
SEMVER = re.compile(r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?")
SECTION = re.compile(r"## (\d\S*)(?: |$)")


class Error(Exception):
    pass


def git(*args) -> str:
    r = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, encoding="utf-8", errors="replace")
    if r.returncode:
        raise Error(f"git {args[0]}: {r.stderr.strip()}")
    return r.stdout


def paths() -> list:
    return sorted(p for p in CHANGESETS.glob("*.md") if p.name != "README.md")


def parse(path: Path):
    """(bump, text) of a changeset; (None, "") for an empty one."""
    raw = path.read_bytes()
    if b"\r" in raw:
        raise Error(f"{path}: use LF line endings, found CR or CRLF")
    if not NAME.fullmatch(path.name):
        raise Error(f"{path}: file name must be the branch name (letters, digits, `.`, `_`, `-`)")
    lines = raw.decode("utf-8").splitlines()
    if not lines or lines[0] != "---" or "---" not in lines[1:]:
        raise Error(f"{path}:1: must start with front matter between two `---` lines")
    end = lines.index("---", 1)
    head = [line for line in lines[1:end] if line.strip()]
    text = "\n".join(lines[end + 1:]).strip()
    if not head:
        if text:
            raise Error(f'{path}: has text but no `"{PACKAGE}": patch|minor|major` line')
        return None, ""
    m = ENTRY.fullmatch(head[0].strip())
    if len(head) != 1 or not m or m.group(2) != PACKAGE or m.group(3) not in HEADINGS:
        raise Error(f'{path}: front matter must be the one line `"{PACKAGE}": patch|minor|major`')
    if not text:
        raise Error(f"{path}: says nothing about the change")
    if re.search(r"^#{1,6} ", text, re.M):
        raise Error(f"{path}: no headings, the text becomes a list item in CHANGELOG.md")
    return m.group(3), text


def check() -> list:
    problems = []
    for p in paths():
        try:
            parse(p)
        except (Error, UnicodeDecodeError) as e:
            problems.append(str(e))
    return problems


def add(name: str, bump: str, text: str) -> Path:
    path, n = CHANGESETS / f"{name}.md", 2
    while path.exists():
        path, n = CHANGESETS / f"{name}-{n}.md", n + 1
    head = f'"{PACKAGE}": {bump}\n' if bump else ""
    body = f"\n{text.strip()}\n" if bump else ""
    path.write_text(f"---\n{head}---\n{body}", encoding="utf-8", newline="\n")
    try:
        parse(path)
    except Error:
        path.unlink()
        raise
    return path


def pull_request(path: Path) -> str:
    """` (#N)` of the squash commit that added the file, or nothing."""
    try:
        subject = git("log", "-1", "--diff-filter=A", "--format=%s", "--", str(path)).strip()
    except Error:
        return ""
    m = re.search(r"\(#\d+\)$", subject)
    return f" {m.group()}" if m else ""


def item(text: str, suffix: str) -> str:
    first, *rest = text.split("\n")
    return "\n".join([f"- {first}{suffix}"] + [f"  {line}" if line.strip() else "" for line in rest])


def semver_key(version: str):
    m = SEMVER.fullmatch(version)
    if not m:
        raise Error(f"{version}: not a SemVer version such as 1.2.0 or 1.2.0-alpha.1")
    pre = m.group(4)
    ids = [(0, int(i), "") if i.isdigit() else (1, 0, i) for i in pre.split(".")] if pre else []
    return tuple(int(m.group(i)) for i in (1, 2, 3)), pre is None, ids


def sections(text: str) -> list:
    """[(version, start line, end line)] of CHANGELOG.md, in file order."""
    lines = text.splitlines()
    starts = [(m.group(1), n) for n, line in enumerate(lines) if (m := SECTION.match(line))]
    return [(v, n, starts[i + 1][1] if i + 1 < len(starts) else len(lines))
            for i, (v, n) in enumerate(starts)]


def release(version: str, date: str) -> int:
    """Move every changeset into a new section on top of CHANGELOG.md; returns how many had text."""
    key = semver_key(version)
    problems = check()
    if problems:
        raise Error("\n".join(problems))
    old = CHANGELOG.read_text(encoding="utf-8")
    have = sections(old)
    if have and key <= semver_key(have[0][0]):
        raise Error(f"{version} is not newer than {have[0][0]}, the latest section of CHANGELOG.md")
    found = paths()
    groups = {bump: [] for bump in HEADINGS}
    for p in found:
        bump, text = parse(p)
        if bump:
            # A text that names its own pull requests (an aggregate) keeps those.
            groups[bump].append(item(text, "" if "(#" in text else pull_request(p)))
    count = sum(map(len, groups.values()))
    if not count:
        raise Error("no unreleased changeset has any text")
    parts = [f"## {version} ({date})"]
    for bump, entries in groups.items():
        if entries:
            parts += [f"### {HEADINGS[bump]}", "\n".join(entries)]
    lines = old.splitlines()
    at = have[0][1] if have else len(lines)
    before, after = "\n".join(lines[:at]).rstrip(), "\n".join(lines[at:]).strip()
    new = "\n\n".join(filter(None, [before, *parts, after])) + "\n"
    CHANGELOG.write_text(new, encoding="utf-8", newline="\n")
    for p in found:
        p.unlink()
    return count


def notes(version: str) -> str:
    left = paths()
    if left:
        raise Error(f"{len(left)} changesets are not in CHANGELOG.md yet: run `tools/changesets.py version` "
                    f"in a release PR and tag its merge commit ({', '.join(p.name for p in left[:5])})")
    text = CHANGELOG.read_text(encoding="utf-8")
    for v, start, end in sections(text):
        if v == version:
            return "\n".join(text.splitlines()[start + 1:end]).strip() + "\n"
    raise Error(f"CHANGELOG.md has no section `## {version}`")


def status(since: str = None):
    if since:
        changed = git("diff", "--name-only", "--diff-filter=AM", f"{since}...HEAD", "--",
                      ".changeset", "CHANGELOG.md").split()
        if not [c for c in changed if c != ".changeset/README.md"]:
            raise Error("no changeset in this change: add one with `python3 tools/changesets.py add` "
                        "(`--empty` when it has nothing to tell users), see .changeset/README.md")
    for p in paths():
        bump, text = parse(p)
        print(f"{bump or 'empty':<6} {p.name}: {text.splitlines()[0] if text else '-'}")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("add", help="write a changeset for the current branch")
    g = p.add_mutually_exclusive_group(required=True)
    g.add_argument("--bump", choices=list(HEADINGS))
    g.add_argument("--empty", action="store_true", help="the change has nothing to tell users")
    p.add_argument("--name", help="file name without .md (default: from the branch)")
    p.add_argument("text", nargs="?", default="")
    sub.add_parser("check", help="validate every changeset")
    p = sub.add_parser("status", help="list the unreleased changesets")
    p.add_argument("--since", metavar="REF", help="fail when no changeset was added after REF")
    p = sub.add_parser("version", help="move the changesets into a new CHANGELOG.md section")
    p.add_argument("version")
    p.add_argument("--date", default=datetime.date.today().isoformat())
    p = sub.add_parser("notes", help="print the CHANGELOG.md section of a version")
    p.add_argument("version")
    a = ap.parse_args()
    try:
        if a.cmd == "add":
            if a.empty and a.text:
                raise Error("an empty changeset has no text")
            name = a.name or branch_slug(git("branch", "--show-current").strip())
            if not name:
                raise Error("not on a branch: pass --name")
            print(f"wrote {add(name, a.bump, a.text).relative_to(ROOT)}")
        elif a.cmd == "check":
            problems = check()
            if problems:
                raise Error("\n".join(problems))
            print(f"ok: {len(paths())} unreleased changesets")
        elif a.cmd == "status":
            status(a.since)
        elif a.cmd == "version":
            print(f"CHANGELOG.md: {a.version} with {release(a.version, a.date)} changes")
        elif a.cmd == "notes":
            sys.stdout.write(notes(a.version))
    except Error as e:
        sys.exit(str(e))


if __name__ == "__main__":
    main()
