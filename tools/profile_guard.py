#!/usr/bin/env python3
"""Stop new scattered "which game is this?" tests in production Rust code (ADR 0017).

    python3 tools/profile_guard.py check                # this checkout against its merge base with origin/main
    python3 tools/profile_guard.py check --since REF    # against the merge base with REF (CI: HEAD^1)
    python3 tools/profile_guard.py count [--files]      # how many there are, per crate or per file

`check` fails when a crate has more statements that test the game profile than at the merge base. It
compares two trees and keeps no baseline file, so parallel pull requests have nothing to conflict on.

A statement counts, once, when it names a profile (`Profile::X`, `UiProfile::X`, also through an import
alias, a bare import or `Self::X`) or calls a family function (`FAMILIES`). A condition in front of a
block, a match arm and a field are statements of their own; line breaks play no part. Free are:

- test code, `sta_testkit` and the `fake.rs` fixtures;
- `rules.rs` files, where a subject keeps what differs between the games;
- the loaders in `sta_content` (`LOADERS`), where a key is read or ignored per game;
- the patterns of a `match` that names every game and has no catch-all: the compiler reports it when a
  game is added.

Moved code does not count as new: the count is per crate, all `sta64*` crates are one (ADR 0016), and a
statement that disappears in one crate and appears in another is booked over.

A justified test elsewhere gets a comment with the reason (10 characters or more), on one of its lines or
directly above the statement and its attributes:

    // profile-guard: allow, <why this cannot be a rule>

Above a statement that holds a closure, a `match` or a struct value it covers the tests in there too, but
not in the `{}` bodies of `if`, `else`, loops, functions and arms, nor in plain blocks. `check` lists the added ones, for the reviewer, and
warns about a `profile-guard` comment that is not in this form or belongs to no test.
"""
import argparse
import bisect
import functools
import os
import re
import subprocess
import sys
from collections import Counter, defaultdict, namedtuple
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# The enums that name a game, and the crate that defines each.
ENUMS = {"Profile": "sta_content", "UiProfile": "sta64_shared"}
# Methods of `Profile` that answer for a group of games.
FAMILIES = ("is_armada2", "has_fo_hook", "is_fleet_ops4_family", "is_stock_armada", "is_original_game")
# The modules of `sta_content` that read game data, with their submodules. A new or renamed loader is
# entered here.
LOADERS = frozenset("""admirals_log aip ammunition build_availability confinement coverage db explosion
    explosion_object freight json5 map mine_array modules odf planet profile race setup_sliders
    target_hardpoints team_palette tech_level techtree unit weapon""".split())

Hit = namedtuple("Hit", "line text key allowed")  # allowed: the reason, or None
FORM = "// profile-guard: allow, <reason of 10 characters or more>"

TOKEN = re.compile(r'''//[^\n]*|/\*.*?\*/|(?<!\w)b?r(#*)".*?"\1|"(?:\\.|[^"\\])*"'''
                   r"""|'(?:\\(?:x..|u\{[^}]*\}|.)|[^'\\\n])'(?!\w)""", re.S)
BRACKET = re.compile(r"[()\[\]{}]")
CFG = re.compile(r"#(!?)\[cfg\(")
QUICK = re.compile(r"Profile\b|(?i:profile-guard)|" + "|".join(FAMILIES))
TEST_FILE = re.compile(r"(^|[/_])tests?(\.rs$|/)|/fake\.rs$")
SOURCE = re.compile(r"crates/[^/]+/src/.+\.rs")
MARK = re.compile(r"(?://|/\*)[/!*]*\s*profile-guard\b(.*)", re.I)
ALLOW = re.compile(r":\s*allow,\s*(\S.{9,})")
CLOSURE = re.compile(r"\|[^|;{}=]*\|")
ITEM = re.compile(r"\s*(?:pub\b(?:\s*\([^)]*\))?\s*)?(?:(fn|unsafe|async|extern|mod|struct|enum|union|trait|impl|macro_rules)"
                  r"|(const\s+(?:unsafe\s+)?fn)|(use|const|static|type|let))\b(?!\s*:)")
# Words in front of a block that has statements of its own, so that a comment above does not reach into it.
BLOCK = re.compile(r"\b(?:if|else|for|while|loop|unsafe|async|fn|mod|struct|enum|union|trait|impl|extern|macro_rules)\b")
NESTED = re.compile(r"[(\[{][^()\[\]{}]*[)\]}]")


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


def skip(code: str, i: int) -> int:
    """Offset behind the generics `<..>` or the closure parameters `|..|` that start at `i`, or `i`."""
    before = code[max(0, i - 1):i]
    if code[i] == "<" and (before.isalnum() or before in ("_", ":")):
        depth, k = 0, i
        while k < len(code):
            if code[k] in "<>" and code[k - 1:k + 1] != "->":
                depth += 1 if code[k] == "<" else -1
                if depth == 0:
                    return k + 1
            elif code[k] in ";{}|" or code.startswith("&&", k):
                break
            k += 1
    elif code[i] == "|":
        left = code[max(0, i - 200):i].rstrip()
        m = CLOSURE.match(code, i)
        if m and (left[-1:] in ("=", ">", "(", "[", ",", "{", ";", "&") or re.search(r"\b(?:move|return|else)$", left)):
            return m.end()
    return i


def find(code: str, start: int, end: int, *wanted) -> int:
    """Offset of the first of `wanted` outside brackets, generics and closure parameters, or `end`."""
    i = start
    while i < end:
        if code.startswith(wanted, i):
            return i
        i = close(code, i) + 1 if code[i] in "([{" else max(skip(code, i), i + 1) if code[i] in "<|" else i + 1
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


def item_end(code: str, start: int) -> int:
    """Offset of the last character of the item, statement, field, variant or arm at `start`."""
    item = ITEM.match(code, start)
    if item:
        stop = find(code, start, len(code), *(";" if item.group(3) else ";{"))
        return close(code, stop) if code[stop:stop + 1] == "{" else stop
    stop = find(code, start, len(code), ";", ",", "}", "=>", "{")
    while code[stop:stop + 1] == "{":
        stop = close(code, stop)
        more = re.compile(r"\s*(?:=>|(?:if\b[^{;]*)=>|else\b[^{;]*\{)").match(code, stop + 1)
        if not more:
            return stop
        stop = more.end() - 1 if code[more.end() - 1] == "{" else more.end() - 2
    if code.startswith("=>", stop):
        body = stop + 2 + re.match(r"\s*", code[stop + 2:]).end()
        stop = close(code, body) if code[body:body + 1] == "{" else find(code, body, len(code), ",", "}", ";")
        return stop if code[body:body + 1] == "{" or code[stop:stop + 1] != "}" else stop - 1
    return stop - 1 if code[stop:stop + 1] == "}" else stop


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
        items.append((m.start(), min(item_end(code, i) + 1, len(code))))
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

Part = namedtuple("Part", "start end above")  # above: the part whose comment covers this one too, or None


def has_statements(head: str) -> bool:
    """Whether the block behind `head` is a body: of an item, `if`, `else`, a loop or an arm, or a plain block."""
    n = 1
    while n:
        head, n = NESTED.subn("", head)
    head = head.rpartition("=>")[2]
    return not head.strip() or BLOCK.search(head) is not None


def parts(code: str) -> list:
    """The statements of a file, in order.

    A block ends a statement, except the one around a single expression after `=>` or closure parameters:
    rustfmt adds and removes that one."""
    found, start, above = [], 0, None
    head = 0  # where the text in front of the next bracket begins, inside the innermost open one
    stack = []  # (whether the bracket holds statements, `above` and `head` behind it, whether it ends an arm)
    i, closure = 0, None  # closure: where the last closure parameters end

    def cut(end: int):
        nonlocal start
        piece = code[start:end]
        if piece.strip():
            found.append(Part(start + len(piece) - len(piece.lstrip()), start + len(piece.rstrip()), above))
        start = end

    for m in re.finditer(r"[()\[\]{};,<|]", code):
        at, c = m.start(), m.group()
        if at < i:
            continue
        i = at + 1
        splits = not stack or stack[-1][0]
        if c in "<|":
            i = max(skip(code, at), i)
            closure = i if c == "|" and i > at + 1 else closure
        elif c in ";,":
            head = i
            if splits:
                cut(i)
        elif c in "([":
            stack.append((False, above, head, False))
            head = i
        elif c == "{":
            arm = splits and code[start:at].rstrip().endswith("=>")
            end = close(code, at)
            if (arm or closure and not code[closure:at].strip()) and find(code, i, end, ";") == end:
                stack.append((False, above, head, arm))
                head = i
                continue
            body = has_statements(code[head:at])
            inside = len(found) if code[start:at].strip() else above
            cut(at)
            start = i
            stack.append((True, above if splits else inside, head, False))
            above, head = None if body else inside, i
        elif stack:
            statements, above_after, head, arm = stack.pop()
            if statements:
                cut(at)
                start = i
            elif arm:
                cut(i)
            above = above_after
            if statements and (not stack or stack[-1][0]) or arm:
                head = i
    cut(len(code))
    return found


def key(statement: str) -> str:
    """A statement as moved or reformatted code keeps it: no spaces, visibility or path in front of the type."""
    bare = re.sub(r"(?:\w+\s*::\s*)+(?=\w*Profile\s*::)|\bpub(?:\([^)]*\))?\s+", "", statement)
    return re.sub(r",(?=[)\]}])|[,;]$", "", re.sub(r"\s+", "", bare))


class Comments:
    """The `profile-guard` comments of a file, and which of them a counted statement has used."""

    def __init__(self, text: str, code: str):
        self.raw, blanked = text.split("\n"), code.split("\n")
        self.alone = [bool(r.strip()) and not b.strip() for r, b in zip(self.raw, blanked)]
        self.marks = {n: m.group(1) for n, line in enumerate(self.raw) if (m := MARK.search(line))}
        self.used = set()

    def reason(self, first: int, last: int):
        """The reason given on the lines from `first` to `last` or in the comment above them, or None."""
        lines = list(range(first, last + 1))
        while first and self.alone[first - 1]:
            first -= 1
            lines.append(first)
        for n in lines:
            if n in self.marks:
                self.used.add(n)
                m = ALLOW.match(self.whole(n))
                if m:
                    return m.group(1).strip()
        return None

    def whole(self, n: int) -> str:
        """The comment on line `n` with the comment lines that go on below it."""
        text = [self.marks[n]]
        while self.alone[n] and n + 1 < len(self.raw) and self.alone[n + 1] and n + 1 not in self.marks:
            n += 1
            text.append(self.raw[n].strip().lstrip("/").strip())
        return " ".join(text)

    def faults(self) -> list:
        out = []
        for n in self.marks:
            wrong = f"write it as `{FORM}`" if not ALLOW.match(self.whole(n)) else \
                "no counted statement on this line or directly below" if n not in self.used else None
            if wrong:
                out.append(Hit(n + 1, self.raw[n].strip(), key(self.raw[n]), wrong))
        return out


@functools.cache
def scan(text: str, enums: tuple):
    """([Hit] of the statements of one file that count, [Hit] of its comments that do nothing)."""
    if not QUICK.search(text):
        return [], []
    whole = blank(text)
    code, names = names_of(without_tests(whole)[0], enums)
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
    comments, found = Comments(text, whole), []
    line_ends = [m.start() for m in re.finditer(r"\n", code)]
    line = functools.partial(bisect.bisect_left, line_ends)
    split_up = parts(code) if starts else []
    first = {}  # the first test in each statement
    for a in sorted(starts):
        first.setdefault(bisect.bisect_right(split_up, a, key=lambda p: p.start) - 1, a)
    for n, a in first.items():
        why, at = None, n
        while why is None and at is not None:
            why = comments.reason(line(split_up[at].start), line(split_up[at].end - 1))
            at = split_up[at].above
        shown = comments.raw[line(a)].strip()
        found.append(Hit(line(a) + 1, shown, key(code[split_up[n].start:split_up[n].end]), why))
    return found, comments.faults()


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

    def counted(self, loaders=frozenset()) -> dict:
        """{path: (hits, idle comments)} of the files that are not free and have some."""
        enums = tuple(frozenset(self.variants(*e)) for e in ENUMS.items())
        if not enums[0]:
            raise Error("found no `enum Profile` in sta_content: tell ENUMS in tools/profile_guard.py where it went")
        tests = [t for path, text in self.files.items() for t in test_modules(path, text)]
        folders, single = tuple(t for t in tests if t.endswith("/")), frozenset(tests)
        found = {}
        for path, text in self.files.items():
            if not (free(path) or path in loaders or path in single or path.startswith(folders)):
                result = scan(text, enums)
                if any(result):
                    found[path] = result
        return found

    def variants(self, enum: str, crate: str) -> list:
        """The variants of the enum as that crate defines it; other enums of the name are not the game's."""
        for path, text in sorted(self.files.items()):
            if crate_of(path) != crate or f"enum {enum}" not in text:
                continue
            code = without_tests(blank(text))[0]
            m = re.search(rf"\bpub enum {enum}\s*\{{", code)
            if m:
                body = code[m.end():close(code, m.end() - 1)]
                return re.findall(r"^\s*([A-Z]\w*)\s*,?\s*$", body, re.M)
        return []


def crate_of(path: str) -> str:
    """The crate a file counts for: the client's crates are one."""
    crate = path.split("/")[1]
    return "sta64" if crate.startswith("sta64") else crate


def loader(path: str) -> bool:
    return crate_of(path) == "sta_content" and path.split("/")[3].removesuffix(".rs") in LOADERS


def free(path: str) -> bool:
    return (crate_of(path) == "sta_testkit" or loader(path)
            or TEST_FILE.search(path) is not None or re.search(r"/rules(\.rs$|/)", path) is not None)


# Comparing

Growth = namedtuple("Growth", "crate before after new")  # new: [(path, hit)] of the statements that were not there


def by_crate(found: dict) -> dict:
    """{crate: Counter of keys} of {path: hits}."""
    out = defaultdict(Counter)
    for path, hits in found.items():
        out[crate_of(path)].update(h.key for h in hits)
    return out


def added(found: dict, had: dict) -> list:
    """The hits of `found` beyond those in `had`, as [(path, hit)]."""
    left, out = {crate: Counter(keys) for crate, keys in had.items()}, []
    for path, hits in sorted(found.items()):
        keys = left.get(crate_of(path), Counter())
        for h in hits:
            if keys[h.key]:
                keys[h.key] -= 1
            else:
                out.append((path, h))
    return out


def kinds(counted: dict):
    """The hits of `Tree.counted` as {path: hits}: without an allow comment, with one, and the idle comments."""
    return ({p: [h for h in hits if h.allowed is None] for p, (hits, _) in counted.items()},
            {p: [h for h in hits if h.allowed is not None] for p, (hits, _) in counted.items()},
            {p: idle for p, (_, idle) in counted.items()})


def compare(before: dict, after: dict):
    """([Growth] of the crates with more tests than before, [(path, hit)] newly allowed, [(path, hit)] of the
    new comments that do nothing)."""
    (old, old_allowed, old_idle), (new, allowed, idle) = kinds(before), kinds(after)
    was, now = by_crate(old), by_crate(new)
    for crate in list(now):  # book statements that moved between crates to their new crate
        for other in list(was):
            moved = (now[crate] - was[crate]) & (was[other] - now[other])
            if other != crate and moved:
                was[crate] += moved
                was[other] -= moved
    fresh = added(new, was)
    grown = [Growth(c, was[c].total(), now[c].total(), [n for n in fresh if crate_of(n[0]) == c])
             for c in sorted(now) if now[c].total() > was[c].total()]
    return grown, added(allowed, by_crate(old_allowed)), added(idle, by_crate(old_idle))


def renamed_loaders(base: str, head) -> frozenset:
    """The files of `sta_content` that git sees as a loader under a new name."""
    fields = git("diff", "--name-status", "-M", "-l0", "--diff-filter=R", "-z", base, *([head] if head else []),
                 "--", "crates/sta_content/src").split("\0")
    return frozenset(new for old, new in zip(fields[1::3], fields[2::3]) if SOURCE.fullmatch(old) and loader(old))


ADVICE = """\
{names}: more tests of the game profile than before.

Put what differs between the games into the `rules.rs` of its subject: one value named for the behaviour,
chosen by one `match` over every game without `_`. The code then asks the rule, not the game. Reading or
ignoring a data key per game belongs in the `sta_content` loaders; a new, split or renamed loader file is
entered in LOADERS in tools/profile_guard.py. If the test has to stay where it is, say why in a comment on
its line or directly above the statement, for the reviewer:
    {form}
See the head of tools/profile_guard.py and ADR 0017."""


def check(since: str, head=None) -> int:
    base = git("merge-base", since, head or "HEAD").strip()
    grown, allowed, idle = compare(Tree(base).counted(), Tree(head).counted(renamed_loaders(base, head)))
    for path, h in idle:
        report("warning", path, h, f"this comment allows nothing: {h.allowed}")
    for path, h in allowed:
        report("notice", path, h, f"allowed: {h.allowed}")
    for g in grown:
        print(f"{g.crate}: {g.after} tests of the game profile, {g.after - g.before} more than before "
              f"({g.before}). Not there before in this form:")
        for path, h in g.new:
            report("error", path, h, "new or changed test of the game profile")
    if grown:
        print("\n" + ADVICE.format(form=FORM, names=", ".join(g.crate for g in grown)))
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
    for path, hits in kinds(Tree().counted())[0].items():
        totals[path if files else crate_of(path)] += len(hits)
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
