#!/usr/bin/env python3
"""List the install-gated tests by what they need: they, or a helper they call, ask for a game install.

  tools/gated_tests.py           the names tools/run-gated has to add to its filter "install", one per line
  tools/gated_tests.py --files   the same tests with their file

Read from the source text, so a new gated test is found whatever its name or its file's name. A helper is followed
within its file, and within its crate when its name is defined there only once (not
out of an integration test, which is a program of its own).
"""
import re
import sys
from pathlib import Path

GATE = re.compile(r"STA64_TEST_(?:A1|A2_STOCK|ROOTS|FO327|DW|EVOLUTION)_INSTALL|STA64_TEST_INSTALL|STA64_TEST_(?:BMP|BZN|A2_BZN)_DIRS"
                  r"|(?:testsupport|testkit|sta_testkit)::(?:install|install_with_mod|find|game|game_root)\(")
FN = re.compile(r"^[ \t]*(#\[test\][^\n]*\s*(?:#\[[^\n]*\s*)*)?(?:pub(?:\([^)]*\))? )?fn (\w+)", re.M)


def functions(path):
    """(name, is a test, body) of every function of the file."""
    text = re.sub(r"^\s*//.*$", "", path.read_text(encoding="utf-8", errors="replace"), flags=re.M)
    found = [(m.start(), m.group(2), bool(m.group(1))) for m in FN.finditer(text)]
    ends = [f[0] for f in found[1:]] + [len(text)]
    return [(name, test, text[start:end].split("{", 1)[-1]) for (start, name, test), end in zip(found, ends)]


def gated_tests(crate):
    """(file, test) of the crate's install-gated tests."""
    files = {p: functions(p) for d in ("src", "tests") for p in sorted((crate / d).rglob("*.rs"))
             if p.name != "testsupport.rs"}
    count = {}
    for fns in files.values():
        for name, _, _ in fns:
            count[name] = count.get(name, 0) + 1
    calls = {(p, i): set(re.findall(r"\b(\w+)\(", body)) for p, fns in files.items() for i, (_, _, body) in enumerate(fns)}
    gated = {(p, i) for p, fns in files.items() for i, (_, _, body) in enumerate(fns) if GATE.search(body)}
    while True:
        near = {p: {files[p][i][0] for q, i in gated if q == p} for p in files}
        far = {files[p][i][0] for p, i in gated if count[files[p][i][0]] == 1 and p.parent != crate / "tests"}
        more = {k for k, called in calls.items() if k not in gated and called & (near[k[0]] | far)}
        if not more:
            break
        gated |= more
    return sorted({(p, files[p][i][0]) for p, i in gated if files[p][i][1]})


def missed(repo):
    """The gated tests the filter "install" does not select: it sees the test's module path and name, and an
    integration test's file is no part of them."""
    out = []
    for crate in sorted((repo / "crates").iterdir()):
        if crate.name == "sta_testkit":
            continue
        for path, name in gated_tests(crate):
            rel = path.relative_to(crate)
            if "install" not in (name if rel.parts[0] == "tests" else f"{rel.with_suffix('')}::{name}"):
                out.append((path.relative_to(repo), name))
    return out


if __name__ == "__main__":
    tests = missed(Path(__file__).resolve().parent.parent)
    if "--files" in sys.argv[1:]:
        print("\n".join(f"{path}: {name}" for path, name in tests))
    else:
        print("\n".join(sorted({name for _, name in tests})))
