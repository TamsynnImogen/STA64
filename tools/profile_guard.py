#!/usr/bin/env python3
"""Stop new scattered "which game is this?" tests in production Rust code (ADR 0017).

    python3 tools/profile_guard.py check                # this checkout against its merge base with origin/main
    python3 tools/profile_guard.py check --since REF    # against the merge base with REF (CI: HEAD^1)
    python3 tools/profile_guard.py count [--files]      # how many there are, per crate or per file

`check` fails when a crate has more lines that test the game profile than at the merge base. It
compares two trees and keeps no baseline file, so parallel pull requests have nothing to conflict on.

A line counts when it names a profile (`Profile::X`, `UiProfile::X`, also through an import alias, a
bare import or `Self::X`) or calls a family function (`FAMILIES`). A condition that goes on in lines
starting with `|` or `&&` is one line. Free are:

- test code, `sta_testkit` and the `fake.rs` fixtures;
- `rules.rs` files, where a subject keeps what differs between the games;
- the loaders in `sta_content` (`LOADERS`), where a key is read or ignored per game;
- the patterns of a `match` that names every game and has no catch-all: the compiler reports it when a
  game is added.

Moved code does not count as new, not even in another crate: a renamed file keeps its count, and a line
that disappears in one crate and appears in another is booked over.

A justified test elsewhere gets a comment with the reason, on its line or directly above:

    // profile-guard: allow, <why this cannot be a rule>

`check` lists the added ones, for the reviewer.
"""
import argparse
import functools
import os
import re
import subprocess
import sys
from collections import Counter, defaultdict, namedtuple
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ENUMS = ("Profile", "UiProfile")
# Methods of `Profile` that answer for a group of games.
FAMILIES = ("is_armada2", "has_fo_hook")
# The modules of `sta_content` that read game data, with their submodules. A new loader is added here.
LOADERS = frozenset("""admirals_log aip ammunition build_availability confinement coverage db explosion
    explosion_object freight json5 map mine_array modules odf planet profile race setup_sliders
    target_hardpoints team_palette tech_level techtree unit weapon""".split())

Hit = namedtuple("Hit", "line text key allowed")  # allowed: the reason, or None

TOKEN = re.compile(r'''//[^\n]*|/\*.*?\*/|(?<!\w)b?r(#*)".*?"\1|"(?:\\.|[^"\\])*"'''
                   r"""|'(?:\\(?:x..|u\{[^}]*\}|.)|[^'\\\n])'(?!\w)""", re.S)
BRACKET = re.compile(r"[()\[\]{}]")
CFG = re.compile(r"#(!?)\[cfg\(")
QUICK = re.compile(r"Profile\b|" + "|".join(FAMILIES))
TEST_FILE = re.compile(r"(^|[/_])tests?(\.rs$|/)|/fake\.rs$")
SOURCE = re.compile(r"crates/[^/]+/src/.+\.rs")
ALLOW = re.compile(r"//\s*profile-guard:\s*allow,\s*(\S.{9,})")


class Error(Exception):
    pass


def spaces(text: str) -> str:
    return re.sub(r"[^\n]", " ", text)


def blank(text: str) -> str:
    """The text with comments and the insides of literals as spaces; every offset stays."""
    def one(m):
        t = m.group()
        return spaces(t) if t[0] == "/" else '"' + spaces(t[1:-1]) + '"'
    return TOKEN.sub(one, text)


def wipe(code: str, start: int, end: int) -> str:
    return code[:start] + spaces(code[start:end]) + code[end:]


def close(code: str, start: int) -> int:
    """Offset of the bracket that closes the one at `start`."""
    depth = 0
    for m in BRACKET.finditer(code, start):
        depth += 1 if m.group() in "([{" else -1
        if depth == 0:
            return m.start()
    return len(code)


def find(code: str, start: int, end: int, *wanted) -> int:
    """Offset of the first of `wanted` outside brackets, or `end`."""
    i = start
    while i < end:
        if code.startswith(wanted, i):
            return i
        i = close(code, i) + 1 if code[i] in "([{" else i + 1
    return end


def split(code: str, start: int, end: int, sep: str) -> list:
    """The non-empty pieces of a span between the `sep` outside brackets, as trimmed spans."""
    pieces = []
    while start < end:
        cut = find(code, start, end, sep)
        piece = code[start:cut]
        if piece.strip():
            pieces.append((start + len(piece) - len(piece.lstrip()), start + len(piece.rstrip())))
        start = cut + 1
    return pieces


def enclosing(code: str, at: int):
    """Span of the innermost `{}` block around an offset, or the whole file."""
    depth = 0
    for i in range(at - 1, -1, -1):
        depth += (code[i] == "}") - (code[i] == "{")
        if depth < 0:
            return i, close(code, i)
    return 0, len(code)


# Test-only code

def needs_test(predicate: str) -> bool:
    """Whether a `cfg` predicate holds in test builds only."""
    predicate = predicate.strip()
    if predicate.startswith("all("):
        return any(needs_test(predicate[a:b]) for a, b in split(predicate, 4, len(predicate) - 1, ","))
    return predicate == "test"


def without_tests(code: str):
    """(blanked code without its test-only items, [(start, end)] of those items)."""
    items = []
    for m in CFG.finditer(code):
        end = close(code, m.end() - 1)
        if code[m.start()] == " " or not needs_test(code[m.end():end]):
            continue
        if m.group(1):
            return spaces(code), items
        i = code.find("]", end) + 1
        while code[i:].lstrip()[:1] == "#":  # further attributes
            i = close(code, code.index("[", i)) + 1
        stop = find(code, i, len(code), ";", "{", ",", "}")
        stop = close(code, stop) if code[stop:stop + 1] == "{" else stop
        items.append((m.start(), min(stop + 1, len(code))))
        code = wipe(code, *items[-1])
    return code, items


@functools.cache
def test_modules(path: str, text: str) -> list:
    """Paths (files and folders) of the test-only modules that a file declares with `mod x;`."""
    if "cfg(" not in text:
        return []
    base, code, found = os.path.dirname(path), blank(text), []
    own = base if os.path.basename(path) in ("lib.rs", "main.rs", "mod.rs") else path[:-3]
    for a, b in without_tests(code)[1]:
        mod = re.search(r"\bmod\s+(\w+)\s*;$", code[a:b])
        named = re.search(r'#\[path\s*=\s*"([^"]+)"\]', text[a:b])
        if mod and named:
            found.append(os.path.normpath(f"{base}/{named.group(1)}").replace(os.sep, "/"))
        elif mod:
            found += [f"{own}/{mod.group(1)}.rs", f"{own}/{mod.group(1)}/"]
    return found


# Names of games

def imports(code: str, start: int, end: int, prefix: tuple = ()):
    """(full path, local name) of every leaf of a `use` tree."""
    for a, b in split(code, start, end, ","):
        brace = code.find("{", a, b)
        if brace >= 0:
            yield from imports(code, brace + 1, close(code, brace), prefix + tuple(re.findall(r"\w+", code[a:brace])))
            continue
        path, _, alias = " ".join(code[a:b].split()).partition(" as ")
        names = prefix + tuple(re.findall(r"\w+|\*", path))
        names = names[:-1] if names[-1:] == ("self",) else names
        if names:
            yield names, alias or names[-1]


def names_of(code: str, enums: tuple):
    """(code without `use` items, [(start, end, variant)] of every name of a game)."""
    variants = sorted(set().union(*enums))
    any_variant = "|".join(variants)
    types, bare = {r"\w*Profile"}, []
    for m in re.finditer(r"\buse\s+([^;]+);", code):
        for path, local in imports(code, *m.span(1)):
            if path[-1] in ENUMS:
                types.add(re.escape(local))
            elif len(path) > 1 and re.fullmatch(r"\w*Profile", path[-2]):
                known = {v: v for v in variants} if path[-1] == "*" else {local: path[-1]}
                bare.append(({k: v for k, v in known.items() if v in variants}, enclosing(code, m.start())))
        code = wipe(code, *m.span())
    kinds = "|".join(sorted(types))
    found = {}
    for m in re.finditer(rf"\b(?:{kinds})::({any_variant})\b", code):
        found[m.start()] = (*m.span(), m.group(1))
    for block in re.finditer(rf"\bimpl\s+(?:[\w:]+\s+for\s+)?(?:{kinds})\s*\{{", code):
        for m in re.compile(rf"\bSelf::({any_variant})\b").finditer(code, block.end(), close(code, block.end() - 1)):
            found[m.start()] = (*m.span(), m.group(1))
    for known, (a, b) in bare:
        if known:
            local = "|".join(map(re.escape, known))
            for m in re.compile(rf"(?<![\w:.])({local})\b(?!\s*:)").finditer(code, a, b):
                found[m.start()] = (*m.span(), known[m.group(1)])
    return code, sorted(found.values())


def full_match(code: str, start: int, end: int, names: list, enums: tuple) -> list:
    """The pattern spans of a `match` body that names every game and has no catch-all, else nothing."""
    spans, alternatives = [], []
    while start < end and code[start:end].strip():
        arrow = find(code, start, end, "=>")
        guard = min(find(code, start, arrow, " if ", "\nif "), arrow)
        if guard == arrow:
            spans.append((start, arrow))
            for a, b in split(code, start, arrow, "|"):
                tuple_like = code[a] == "(" and code[b - 1] == ")"
                alternatives.append(split(code, a + 1, b - 1, ",") if tuple_like else [(a, b)])
        body = arrow + 2 + len(code[arrow + 2:end]) - len(code[arrow + 2:end].lstrip())
        if code[body:body + 1] == "{":
            start = close(code, body) + 1
            comma = re.compile(r"\s*,").match(code, start, end)
            start = comma.end() if comma else start
        else:
            start = find(code, body, end, ",") + 1
    named = [[{v for x, _, v in names if a <= x < b} for a, b in alt] for alt in alternatives]
    at = {i for alt in named for i, field in enumerate(alt) if field}
    seen = {v for alt in named for field in alt for v in field}
    if len(at) != 1 or not any(e and e <= seen for e in enums):
        return []
    i = at.pop()
    for alt in alternatives:
        a, b = alt[i] if i < len(alt) else alt[0] if alt else (0, 0)
        if re.fullmatch(r"(?:ref\s+|mut\s+)*[a-z_]\w*", code[a:b]):
            return []
    return spans


# Counting

def key(line: str) -> str:
    """A line as moved code keeps it: no indentation, visibility or path in front of the type."""
    return re.sub(r"(?:\w+::)+(?=\w*Profile::)|\bpub(?:\([^)]*\))?\s+", "", " ".join(line.split()))


@functools.cache
def hits(text: str, enums: tuple) -> list:
    """The lines of one file that count."""
    if not QUICK.search(text):
        return []
    code, names = names_of(without_tests(blank(text))[0], enums)
    free = []
    for m in re.finditer(r"\bmatch\b", code) if names else ():
        brace = find(code, m.end(), len(code), "{", ";")
        if code[brace:brace + 1] == "{":
            end = close(code, brace)
            inside = [n for n in names if brace < n[0] < end]
            if inside:
                free += full_match(code, brace + 1, end, inside, enums)
    starts = [a for a, _, _ in names if not any(x <= a < y for x, y in free)]
    starts += [m.start() for m in re.finditer(rf"(?:\.|::)(?:{'|'.join(FAMILIES)})\b", code)]
    counted, raw, blanked = [], text.split("\n"), code.split("\n")
    last = None
    for n in sorted({code.count("\n", 0, a) for a in starts}):
        joined = last == n - 1 and blanked[n].lstrip().startswith(("|", "&&"))
        last = n
        if joined:
            continue
        counted.append(Hit(n + 1, raw[n].strip(), key(blanked[n]), reason(raw, n)))
    return counted


def reason(raw: list, n: int):
    """The reason of the `profile-guard: allow` comment on line `n` (from 0) or in the comment above it."""
    m = ALLOW.search(raw[n])
    while not m and n and raw[n - 1].lstrip().startswith("//"):
        n -= 1
        m = ALLOW.search(raw[n])
    return m.group(1).strip() if m else None


# Trees

class Tree:
    """The Rust files under `crates/*/src` of a commit, or of the checkout (`ref` None)."""

    def __init__(self, ref=None):
        self.ref, self.files = ref, {}
        if ref is None:
            listed = git("ls-files", "-co", "--exclude-standard", "-z", "--", "crates").split("\0")
            for path in listed:
                if SOURCE.fullmatch(path) and (ROOT / path).is_file():
                    self.files[path] = (ROOT / path).read_text(encoding="utf-8")
        else:
            entries = [e.split("\t") for e in git("ls-tree", "-r", "-z", ref, "--", "crates").split("\0") if e]
            entries = [(meta.split()[2], path) for meta, path in entries if SOURCE.fullmatch(path)]
            for (_, path), text in zip(entries, blobs([sha for sha, _ in entries])):
                self.files[path] = text

    def counted(self) -> dict:
        """{path: hits} of the files that are not free and have some."""
        enums = tuple(frozenset(v) for v in map(self.variants, ENUMS))
        if not enums[0]:
            raise Error("found no `enum Profile`: tell tools/profile_guard.py where it went")
        tests = [t for path, text in self.files.items() for t in test_modules(path, text)]
        folders, single = tuple(t for t in tests if t.endswith("/")), frozenset(tests)
        found = {}
        for path, text in self.files.items():
            if not (free(path) or path in single or path.startswith(folders)):
                lines = hits(text, enums)
                if lines:
                    found[path] = lines
        return found

    def variants(self, enum: str) -> list:
        for text in self.files.values():
            m = re.search(rf"\benum {enum}\s*\{{", text)
            if m:
                code = blank(text)
                body = code[m.end():close(code, m.end() - 1)]
                return re.findall(r"^\s*([A-Z]\w*)\s*,?\s*$", body, re.M)
        return []


def crate_of(path: str) -> str:
    return path.split("/")[1]


def free(path: str) -> bool:
    crate, inside = crate_of(path), path.split("/", 3)[3]
    return (crate == "sta_testkit" or TEST_FILE.search(path) is not None
            or re.search(r"(^|/)rules(\.rs$|/)", inside) is not None
            or crate == "sta_content" and inside.split("/")[0].removesuffix(".rs") in LOADERS)


# Comparing

Growth = namedtuple("Growth", "crate before after new")  # new: [(path, hit)] of the lines that were not there


def by_crate(found: dict, allowed: bool) -> dict:
    """{crate: Counter of line keys} of the hits with or without an allow comment."""
    out = defaultdict(Counter)
    for path, lines in found.items():
        out[crate_of(path)].update(h.key for h in lines if (h.allowed is not None) == allowed)
    return out


def added(found: dict, had: dict, allowed: bool) -> list:
    """The hits of `found` beyond those in `had`, as [(path, hit)]."""
    left, out = {crate: Counter(keys) for crate, keys in had.items()}, []
    for path, lines in sorted(found.items()):
        keys = left.get(crate_of(path), Counter())
        for h in lines:
            if (h.allowed is not None) == allowed:
                if keys[h.key]:
                    keys[h.key] -= 1
                else:
                    out.append((path, h))
    return out


def compare(before: dict, after: dict, renames: dict):
    """([Growth] of the crates with more tests than before, [(path, hit)] newly allowed)."""
    before = {renames.get(path, path): lines for path, lines in before.items()}
    was, now = by_crate(before, False), by_crate(after, False)
    for crate in list(now):  # book lines that moved between crates to their new crate
        for other in list(was):
            moved = (now[crate] - was[crate]) & (was[other] - now[other])
            if other != crate and moved:
                was[crate] += moved
                was[other] -= moved
    new = added(after, was, False)
    grown = [Growth(c, was[c].total(), now[c].total(), [n for n in new if crate_of(n[0]) == c])
             for c in sorted(now) if now[c].total() > was[c].total()]
    return grown, added(after, by_crate(before, True), True)


def renamed(base: str, head) -> dict:
    """{old path: new path} of the files git sees as renamed."""
    fields = git("diff", "--name-status", "-M", "-l0", "--diff-filter=R", "-z", base, *([head] if head else []),
                 "--", "crates").split("\0")
    return {old: new for old, new in zip(fields[1::3], fields[2::3])}


ADVICE = """\
{names}: more tests of the game profile than before.

Put what differs between the games into the `rules.rs` of its subject: one value named for the behaviour,
chosen by one `match` over every game without `_`. The code then asks the rule, not the game. Reading or
ignoring a data key per game belongs in the `sta_content` loaders. If the test has to stay where it is,
say why in a comment on its line or directly above, for the reviewer:
    // profile-guard: allow, <reason>
See the head of tools/profile_guard.py and ADR 0017."""


def check(since: str, head=None) -> int:
    base = git("merge-base", since, head or "HEAD").strip()
    grown, allowed = compare(Tree(base).counted(), Tree(head).counted(), renamed(base, head))
    for path, h in allowed:
        report("notice", path, h, f"allowed: {h.allowed}")
    for g in grown:
        print(f"{g.crate}: {g.after} lines test the game profile, {g.after - g.before} more than before "
              f"({g.before}). Not there before:")
        for path, h in g.new:
            report("error", path, h, "new test of the game profile")
    if grown:
        print("\n" + ADVICE.format(names=", ".join(g.crate for g in grown)))
        return 1
    print("no crate has more tests of the game profile than before")
    return 0


def report(level: str, path: str, h: Hit, what: str):
    print(f"  {path}:{h.line}: {what}: {h.text}")
    if os.environ.get("GITHUB_ACTIONS"):
        print(f"::{level} file={path},line={h.line},title=profile guard::{what} (tools/profile_guard.py)")


def git(*args, data: bytes = None) -> str:
    return run(*args, data=data).decode("utf-8", errors="replace")


def run(*args, data: bytes = None) -> bytes:
    r = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, input=data)
    if r.returncode:
        raise Error(f"git {args[0]}: {r.stderr.decode(errors='replace').strip()}")
    return r.stdout


def blobs(shas: list) -> list:
    out, texts, i = run("cat-file", "--batch", data="\n".join(shas).encode()), [], 0
    for _ in shas:
        head = out.index(b"\n", i)
        size = int(out[i:head].split()[2])
        texts.append(out[head + 1:head + 1 + size].decode("utf-8", errors="replace"))
        i = head + size + 2
    return texts


def count(files: bool):
    totals = Counter()
    for path, lines in Tree().counted().items():
        totals[path if files else crate_of(path)] += sum(h.allowed is None for h in lines)
    for name, n in totals.most_common():
        print(f"{n:5} {name}")
    print(f"{totals.total():5} in all")


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("check")
    p.add_argument("--since", default="origin/main", help="compare with the merge base with this commit")
    p.add_argument("--head", help="the commit to check instead of the files on disk")
    p = commands.add_parser("count")
    p.add_argument("--files", action="store_true")
    args = parser.parse_args(argv)
    try:
        if args.command == "check":
            return check(args.since, args.head)
        count(args.files)
        return 0
    except Error as e:
        print(e, file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
