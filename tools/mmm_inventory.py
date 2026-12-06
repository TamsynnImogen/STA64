#!/usr/bin/env python3
"""Inventory the MMM (Megadroid's Mission Mod) Lua API and STA64's status for it.

Reads the luabind registrations in an MMM source checkout (names only: classes,
namespaces, methods, properties, enum values) and marks each name as bound or
not by STA64's mission runtime, read from the Rust sources under
crates/sta_mission/src/api. Writes a Markdown report. No game files are read
and nothing is counted from them.

MMM (github.com/chreden/mmm) has no licence, so nothing of its code is copied:
this records the API surface STA64's integrated runtime must provide.

usage: mmm_inventory.py <mmm_source_dir | previous MMM_API.md> <out.md> [<repo_root>]

With a previous MMM_API.md as the first argument the name list is taken from
that file's "By area" section, so the status can be refreshed without an MMM
checkout. <repo_root> defaults to the parent of this script's directory.
"""

import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

CLASS = re.compile(r'class_<\s*([^,>]+)[^>]*>\s*\(\s*"([^"]+)"\s*\)')
NAMESPACE = re.compile(r'namespace_\s*\(\s*"([^"]+)"\s*\)')
MODULE = re.compile(r'module\s*\(\s*[^,)]+(?:,\s*"([^"]+)")?\s*\)')
METHOD = re.compile(r'\.def\s*\(\s*"([^"]+)"')
FREE = re.compile(r'(?<![.\w])def\s*\(\s*"([^"]+)"')
PROP = re.compile(r'\.(?:property|def_readonly|def_readwrite)\s*\(\s*"([^"]+)"')
VALUE = re.compile(r'value\s*\(\s*"([^"]+)"')


def scan_bindings(root: Path):
    """{(file, scope): {"methods": set, "props": set, "values": set}}"""
    api = defaultdict(lambda: {"methods": set(), "props": set(), "values": set(), "free": set()})
    for f in sorted(root.rglob("*Binding*.cpp")) + sorted(root.rglob("Globals.cpp")):
        text = f.read_text(errors="replace")
        # Strip comments.
        text = re.sub(r"//[^\n]*", "", text)
        text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
        events = []
        for rx, kind in ((CLASS, "class"), (NAMESPACE, "ns"), (METHOD, "method"), (FREE, "free"), (PROP, "prop"), (VALUE, "value")):
            for m in rx.finditer(text):
                name = m.group(2) if kind == "class" else m.group(1)
                events.append((m.start(), kind, name))
        events.sort()
        scope = "(global)"
        for _, kind, name in events:
            if kind in ("class", "ns"):
                scope = name
                api[(f.name, scope)]  # create
            elif kind == "method":
                api[(f.name, scope)]["methods"].add(name)
            elif kind == "free":
                api[(f.name, scope)]["free"].add(name)
            elif kind == "prop":
                api[(f.name, scope)]["props"].add(name)
            elif kind == "value":
                api[(f.name, scope)]["values"].add(name)
    return api


ROOT = Path(__file__).resolve().parent.parent

# Names STA64 registers on the Lua side: userdata methods and fields (mlua
# add_method / add_field_method_*), table fields and functions (set / raw_set /
# create_function / add_function), taken from the non-test Rust sources.
REG = re.compile(
    r'(?:add_method(?:_mut)?|add_field_method_(?:get|set)|add_function(?:_mut)?|add_meta_method\w*'
    r'|\.set|\.raw_set|set_field|set_fn)\s*\(\s*"([A-Za-z_]\w*)"'
)
# Any string literal that looks like an API name: covers the enum tables
# (ENTITY_TYPES, ORDERS, ...) and name lists the registrations are built from.
LITERAL = re.compile(r'"([A-Za-z_]\w*)"')


def scan_registered(root: Path):
    """(registered names, literal names) in the non-test sources of the mission API."""
    reg, lit = set(), set()
    api = root / "crates" / "sta_mission" / "src" / "api"
    for f in sorted(api.rglob("*.rs")):
        if f.name.startswith("tests") or "tests" in f.parts[len(api.parts):]:
            continue
        text = f.read_text(errors="replace")
        cut = text.find("#[cfg(test)]")
        if cut >= 0:
            text = text[:cut]
        text = re.sub(r"//[^\n]*", "", text)
        reg |= set(REG.findall(text))
        lit |= set(LITERAL.findall(text))
    return reg, lit


def load_doc(path: Path):
    """Re-read the name list from a previous report (same shape scan_bindings returns)."""
    api = {}
    cur = None
    for line in path.read_text().splitlines():
        m = re.match(r"### `([^`]+)` \(([^)]*)\)", line)
        if m:
            cur = api[(m.group(2), m.group(1))] = {"methods": set(), "props": set(), "values": set(), "free": set()}
            continue
        m = re.match(r"\| `([^`]+)` \| (function|property|value) \|", line)
        if m and cur is not None:
            key = {"function": "methods", "property": "props", "value": "values"}[m.group(2)]
            cur[key].add(m.group(1))
    return api


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        sys.exit(2)
    src, out = Path(sys.argv[1]), Path(sys.argv[2])
    root = Path(sys.argv[3]) if len(sys.argv) > 3 else ROOT
    api = load_doc(src) if src.is_file() else scan_bindings(src)
    reg, lit = scan_registered(root)

    def status(kind, n):
        # Values are enum members: bound when the name is a literal in the API sources.
        return "bound" if (n in lit if kind == "values" else n in reg) else "not bound"

    all_names = set()
    for v in api.values():
        all_names |= v["methods"] | v["free"] | v["props"] | v["values"]

    lines = [
        "# MMM Lua API inventory",
        "",
        "Generated by `tools/mmm_inventory.py`; do not edit by hand. It lists the",
        "names MMM's luabind registrations expose (names only; MMM has no licence,",
        "so no code is copied) and, for each, whether STA64's mission runtime binds it.",
        "This is the surface STA64's integrated MMM runtime must provide",
        "(see [MISSIONS.md](MISSIONS.md)). No game files are read.",
        "",
        "Status is read from the Rust sources of `crates/sta_mission/src/api`:",
        "*bound* means the name is registered there as a method, field, function or",
        "table entry (enum members: appears as a name in the enum tables). The check",
        "is by name, not by scope, so a name bound on one class is marked bound on",
        "every class that has it. *not bound* names fall back to the runtime's",
        "permissive stubs. Whether a bound name does the full job is not recorded here.",
        "",
        "Regenerate (needs an MMM source checkout, or the previous report for the",
        "name list):",
        "",
        "```sh",
        "python3 tools/mmm_inventory.py <mmm_source_dir> docs/MMM_API.md",
        "python3 tools/mmm_inventory.py docs/MMM_API.md docs/MMM_API.md   # status only",
        "```",
        "",
    ]
    lines += [f"{len(all_names)} distinct names in the MMM registrations.", "", "## By area", ""]
    for (fname, scope), v in sorted(api.items()):
        names = sorted(v["methods"] | v["free"])
        if not (names or v["props"] or v["values"]):
            continue
        lines.append(f"### `{scope}` ({fname})")
        lines.append("")
        lines.append("| Name | Kind | STA64 |")
        lines.append("|---|---|---|")
        for kind, label, group in (("methods", "function", names), ("props", "property", sorted(v["props"])), ("values", "value", sorted(v["values"]))):
            for n in group:
                lines.append(f"| `{n}` | {label} | {status(kind, n)} |")
        lines.append("")
    out.write_text("\n".join(lines) + "\n")
    print(f"{len(api)} scopes, {len(all_names)} names -> {out}")


if __name__ == "__main__":
    main()
