#!/usr/bin/env python3
"""Behaviour-change and TODO fragments: one file per pull request (or per older chunk).

Pull requests used to append to `docs/BEHAVIOUR_CHANGES.md` and `TODO.md`, so every two of them
conflicted. Each now adds its own file instead, named after its branch (without `wp/`, other `/`
written `-`), and the two old files are short entry points:

- `docs/behaviour-changes/<branch>.md`: starts `# PR #<number>: <title>`, then the evidence grade
  and the table `| key / rule | profiles | before (STA64) | after | why |`.
- `docs/todo/<branch>.md`: starts `# <title>`, then the pull request's `[?]` checks and `[ ]`
  follow-ups (legend in `TODO.md`).

    python3 tools/doc_fragments.py check                  # validate every fragment (CI runs this)
    python3 tools/doc_fragments.py behaviour              # all behaviour changes, newest first
    python3 tools/doc_fragments.py todo [--open|--check]  # TODO items: all, open ones, or the [?] checks
    python3 tools/doc_fragments.py import-behaviour FILE  # `## PR #N:` sections of an old-style file
                                                          # that have no fragment yet become fragments
    python3 tools/doc_fragments.py import-todo FILE       # `##`/`###` sections of an old-style TODO.md
                                                          # whose heading has no fragment yet become fragments

The two import commands split the old files when this layout was introduced and help rebase a
branch made before it; their output is checked like any other fragment.
"""
import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BEHAVIOUR_DIR = ROOT / "docs" / "behaviour-changes"
TODO_DIR = ROOT / "docs" / "todo"
NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*\.md")
PR_HEADING = re.compile(r"# PR #(\d+): \S")
OLD_PR_HEADING = re.compile(r"## PR \(?#(\d+)\)?: (.*)")
ITEM = re.compile(r"(\s*)- \[(.)\]")
MARKS = " ~x?"
TABLE_HEAD = "| key / rule | profiles | before (STA64) | after | why |"


def slug(text: str, limit: int = 60) -> str:
    s = re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")
    if len(s) > limit:
        s = s[:limit + 1].rsplit("-", 1)[0]
    return s


def chunk_slug(parent, title) -> str:
    """File stem of an old TODO.md section: the parent's first word, then the title without
    a leading "Follow-ups from the"."""
    t = re.sub(r"^(follow-ups from (the )?|playtest checks from (the )?)", "", title, flags=re.I)
    short = {"needs": "check", "backward": "compat"}
    head = parent.split()[0].lower() if parent else ""
    return slug((short.get(head, head) + " " + t) if parent else title)


def branch_slug(branch: str) -> str:
    """File name stem for a branch: `wp/SIM-04-weapons` -> `SIM-04-weapons`, `fix/x` -> `fix-x`."""
    b = branch[3:] if branch.startswith("wp/") else branch
    return re.sub(r"[^A-Za-z0-9._-]+", "-", b).strip("-")


def cells(row: str) -> int:
    """Cells of a Markdown table row (an escaped `\\|` does not split)."""
    inner = row.strip()
    if inner.startswith("|"):
        inner = inner[1:]
    if inner.endswith("|") and not inner.endswith("\\|"):
        inner = inner[:-1]
    return len(re.split(r"(?<!\\)\|", inner))


def check_tables(path: Path, lines: list) -> list:
    """Every row of a table has its header's cell count."""
    problems, head, fence = [], None, False
    for n, line in enumerate(lines, 1):
        if line.startswith("```"):
            fence = not fence
        if fence or not line.lstrip().startswith("|"):
            head = None
            continue
        if head is None:
            head = cells(line)
        elif cells(line) != head:
            problems.append(f"{path}:{n}: table row has {cells(line)} cells, its header {head}")
    return problems


def fragments(folder: Path) -> list:
    return sorted(p for p in folder.glob("*.md") if p.name != "README.md")


def check_behaviour(path: Path) -> list:
    lines = path.read_text(encoding="utf-8").splitlines()
    problems = []
    if not NAME.fullmatch(path.name):
        problems.append(f"{path}: file name must be the branch name (letters, digits, `.`, `_`, `-`)")
    if not lines or not PR_HEADING.match(lines[0]):
        problems.append(f"{path}:1: must start `# PR #<number>: <title>` (put the PR number in once it is open)")
    if not any(line.startswith("| key / rule |") for line in lines):
        problems.append(f"{path}: no table `{TABLE_HEAD}`")
    return problems + check_tables(path, lines)


def check_todo(path: Path) -> list:
    lines = path.read_text(encoding="utf-8").splitlines()
    problems = []
    if not NAME.fullmatch(path.name):
        problems.append(f"{path}: file name must be the branch name (letters, digits, `.`, `_`, `-`)")
    if not lines or not lines[0].startswith("# "):
        problems.append(f"{path}:1: must start with a `# ` title")
    for n, line in enumerate(lines, 1):
        m = ITEM.match(line)
        if m and m.group(2) not in MARKS:
            problems.append(f"{path}:{n}: unknown mark `[{m.group(2)}]` (use [ ] [~] [x] [?])")
    return problems + check_tables(path, lines)


def branch_names():
    """Consider checked-out and fetched branches, without needing a network connection."""
    try:
        result = subprocess.run(
            ["git", "for-each-ref", "--format=%(refname)", "refs/heads", "refs/remotes/origin"],
            cwd=ROOT, capture_output=True, encoding="utf-8", errors="replace", check=True,
        )
    except (FileNotFoundError, subprocess.CalledProcessError):
        return  # A source archive can still check the files themselves.
    for ref in result.stdout.splitlines():
        if ref != "refs/remotes/origin/HEAD":
            yield ref.removeprefix("refs/heads/").removeprefix("refs/remotes/origin/")


def collisions(names, stem):
    seen = {}
    for name in sorted(set(names)):
        key = stem(name).casefold()
        if key in seen:
            yield f"fragment name collision: {seen[key]} and {name} both map to {key}"
        seen[key] = name


def check() -> list:
    problems = list(collisions(branch_names(), branch_slug))
    for folder in (BEHAVIOUR_DIR, TODO_DIR):
        paths = fragments(folder)
        problems.extend(collisions((p.name for p in paths), str))
        for path in paths:
            if b"\r" in path.read_bytes():
                problems.append(f"{path}: use LF line endings, found CR or CRLF")
    numbers = {}
    for p in fragments(BEHAVIOUR_DIR):
        problems += check_behaviour(p)
        m = PR_HEADING.match(p.read_text(encoding="utf-8").split("\n", 1)[0])
        if m:
            if m.group(1) in numbers:
                problems.append(f"{p}: PR #{m.group(1)} already has {numbers[m.group(1)].name}")
            numbers[m.group(1)] = p
    for p in fragments(TODO_DIR):
        problems += check_todo(p)
    return problems


# ---------------------------------------------------------------- views


def behaviour_text() -> str:
    def number(p):
        m = PR_HEADING.match(p.read_text(encoding="utf-8").split("\n", 1)[0])
        return int(m.group(1)) if m else 1 << 30  # not numbered yet: on top
    out = []
    for p in sorted(fragments(BEHAVIOUR_DIR), key=lambda p: (-number(p), p.name)):
        text = p.read_text(encoding="utf-8").rstrip("\n")
        out.append("#" + text if text.startswith("# ") else text)  # one level down, under the page title
    return "# Behaviour changes\n\n" + "\n\n".join(out) + "\n"


def items(lines: list):
    """(mark, lines) per list item; continuation lines are indented deeper than the item."""
    cur = None
    for line in lines:
        m = ITEM.match(line)
        if m:
            if cur:
                yield cur
            cur = (m.group(2), len(m.group(1)), [line])
        elif cur and line.strip() and len(line) - len(line.lstrip()) > cur[1]:
            cur[2].append(line)
        else:
            if cur:
                yield cur
            cur = None
    if cur:
        yield cur


def todo_text(marks: str = None) -> str:
    out = []
    for p in fragments(TODO_DIR):
        lines = p.read_text(encoding="utf-8").rstrip("\n").splitlines()
        if marks is None:
            out.append("\n".join(["#" + lines[0]] + lines[1:]))
            continue
        picked = [ln for mark, _, block in items(lines) if mark in marks for ln in block]
        if picked:
            out.append("\n".join([f"## {lines[0][2:]} ({p.relative_to(ROOT)})", ""] + picked))
    return "# STA64 TODO\n\n" + "\n\n".join(out) + "\n"


# ---------------------------------------------------------------- import (old-style files)


def import_behaviour(old: Path, branches: dict = None) -> list:
    """Each `## PR #N: title` section of an old-style BEHAVIOUR_CHANGES.md whose PR has no fragment
    yet becomes `docs/behaviour-changes/<branch>.md` (`branches`: PR number -> branch name; a PR
    without one is named `pr-<number>`). Returns the files written."""
    have = set()
    for p in fragments(BEHAVIOUR_DIR):
        m = PR_HEADING.match(p.read_text(encoding="utf-8").split("\n", 1)[0])
        if m:
            have.add(m.group(1))
    sections, cur = [], None
    for line in old.read_text(encoding="utf-8").splitlines():
        m = OLD_PR_HEADING.match(line)
        if m:
            cur = [m.group(1), m.group(2), []]
            sections.append(cur)
        elif line.startswith("## "):
            cur = None
        elif cur is not None:
            cur[2].append(line)
    written = []
    BEHAVIOUR_DIR.mkdir(parents=True, exist_ok=True)
    for num, title, body in sections:
        if num in have:
            continue
        while body and not body[-1].strip():
            body.pop()
        while body and not body[0].strip():
            body.pop(0)
        stem = branch_slug(branches[num]) if branches and num in branches else f"pr-{num}"
        path = BEHAVIOUR_DIR / f"{stem}.md"
        if path.exists():
            path = BEHAVIOUR_DIR / f"{stem}-{num}.md"
        path.write_text("\n".join([f"# PR #{num}: {title}", ""] + body) + "\n", encoding="utf-8", newline="\n")
        have.add(num)
        written.append(path)
    return written


def split_todo(text: str):
    """(preamble lines, [(parent title or None, title, body lines)]) of an old-style TODO.md."""
    lines = text.splitlines()
    pre, chunks, parent, cur = [], [], None, None
    for line in lines:
        if line.startswith("## ") or line.startswith("### "):
            title = line.split(" ", 1)[1].strip()
            if line.startswith("## "):
                parent = title
                cur = (None, title, [])
            else:
                cur = (parent, title, [])
            chunks.append(cur)
        elif cur is None:
            pre.append(line)
        else:
            cur[2].append(line)
    return pre, chunks


def chunk_title(parent, title) -> str:
    return f"{parent}: {title}" if parent else title


def import_todo(old: Path) -> list:
    """Each `##`/`###` section of an old-style TODO.md whose title has no fragment yet becomes
    `docs/todo/<slug of its title>.md`, titled `<section>: <subsection>`. Empty sections are skipped.
    Returns [(chunk title, file written or None)] in the old file's order."""
    have = {p.read_text(encoding="utf-8").split("\n", 1)[0][2:] for p in fragments(TODO_DIR)}
    _, chunks = split_todo(old.read_text(encoding="utf-8"))
    out = []
    TODO_DIR.mkdir(parents=True, exist_ok=True)
    for parent, title, body in chunks:
        full = chunk_title(parent, title)
        body = list(body)
        while body and not body[-1].strip():
            body.pop()
        while body and not body[0].strip():
            body.pop(0)
        if full in have or not body:
            out.append((full, None))
            continue
        path = TODO_DIR / f"{chunk_slug(parent, title)}.md"
        if path.exists():
            raise SystemExit(f"{path} exists with another title; rename one of them")
        path.write_text("\n".join([f"# {full}", ""] + body) + "\n", encoding="utf-8", newline="\n")
        have.add(full)
        out.append((full, path))
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("check", help="validate every fragment")
    sub.add_parser("behaviour", help="print every behaviour change, newest first")
    p = sub.add_parser("todo", help="print the TODO fragments")
    g = p.add_mutually_exclusive_group()
    g.add_argument("--open", action="store_true", help="only items not done ([ ], [~], [?])")
    g.add_argument("--check", action="store_true", help="only items that need a check by eye ([?])")
    p = sub.add_parser("import-behaviour", help="fragments from an old-style BEHAVIOUR_CHANGES.md")
    p.add_argument("file")
    p.add_argument("--branch", action="append", default=[], metavar="NUMBER=BRANCH",
                   help="name the fragment of PR NUMBER after BRANCH")
    p = sub.add_parser("import-todo", help="fragments from an old-style TODO.md")
    p.add_argument("file")
    a = ap.parse_args()
    if a.cmd == "check":
        problems = check()
        for m in problems:
            print(m, file=sys.stderr)
        if problems:
            sys.exit(1)
        print(f"ok: {len(fragments(BEHAVIOUR_DIR))} behaviour-change and {len(fragments(TODO_DIR))} TODO fragments")
    elif a.cmd == "behaviour":
        sys.stdout.write(behaviour_text())
    elif a.cmd == "todo":
        sys.stdout.write(todo_text(" ~?" if a.open else "?" if a.check else None))
    elif a.cmd == "import-behaviour":
        branches = dict(b.split("=", 1) for b in a.branch)
        for path in import_behaviour(Path(a.file), branches):
            print(f"wrote {path.relative_to(ROOT)}")
    elif a.cmd == "import-todo":
        for title, path in import_todo(Path(a.file)):
            print(f"wrote {path.relative_to(ROOT)}" if path else f"skipped (exists or empty): {title}")


if __name__ == "__main__":
    main()
