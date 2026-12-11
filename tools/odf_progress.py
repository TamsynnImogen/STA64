#!/usr/bin/env python3
"""Per-profile progress of the ODF fidelity work, from the data files alone.

Reads `docs/data/odf_support.csv` (status, `ignored`, `verified`) and `docs/data/odf_keys.csv`
(which games know a key) and counts, per profile, the keys STA64 reads (status yes, partial or
parsed) by their state in that profile. Each key falls in exactly one column, tested in this order:

- ignored: the profile is in the key's `ignored` cell (no effect in that game, STA64 takes nothing);
- verified: the profile has a grade in the `verified` cell (`exe`, `data`, `derived` or `bench`);
- not in game: no data scan of that game knows the key;
- unverified: none of the above.

    python3 tools/odf_progress.py            # print the table
    python3 tools/odf_progress.py --write     # replace the table block in docs/data/README.md

`tools/data_inventory.py` writes the same table when it regenerates the README.
"""
import argparse
import csv
import sys
from pathlib import Path

DATA = Path(__file__).resolve().parent.parent / "docs" / "data"
PROFILES = ("A1", "A2", "FO3", "FO4", "Roots")
STATUSES = ("yes", "partial", "parsed")
GRADES = ("exe", "data", "derived", "bench")
BEGIN = "<!-- progress:begin (tools/odf_progress.py) -->"
END = "<!-- progress:end -->"


def parse_verified(cell: str, where: str) -> dict:
    """`A1:exe;A2:exe;FO3:derived` into {profile: grade}."""
    out = {}
    for part in filter(None, (cell or "").split(";")):
        game, _, grade = part.partition(":")
        if game not in PROFILES or grade not in GRADES:
            sys.exit(f"{where}: bad verified entry {part!r} (use <{'|'.join(PROFILES)}>:<{'|'.join(GRADES)}>)")
        out[game] = grade
    return out


def in_game(row: dict, profile: str) -> bool:
    """Whether the data scan knows the key in that profile (odf_keys.csv game columns)."""
    a1, a2, fo = row["A1"], row["A2"], row["FO"]
    if profile == "A1":
        return a1 in ("1", "?", "x")
    if profile == "A2":
        return a2 in ("1", "?", "x")
    if profile == "FO4":
        return fo in ("1", "4", "?", "x")
    return fo in ("1", "?", "x")  # FO3 and Roots: not the keys of FO 4.0 only


def progress(support: Path = DATA / "odf_support.csv", keys: Path = DATA / "odf_keys.csv"):
    """{profile: dict(verified, ignored, not_in_game, unverified, total)} and the key count."""
    known = {}
    for r in csv.DictReader(open(keys, newline="")):
        known[r["key"].lower()] = r
    counts = {p: dict(verified=0, ignored=0, not_in_game=0, unverified=0) for p in PROFILES}
    n = 0
    for r in csv.DictReader(open(support, newline="")):
        if r["status"] not in STATUSES:
            continue
        n += 1
        ver = parse_verified(r.get("verified", ""), f"{support}: {r['key']}")
        ign = set(filter(None, r["ignored"].split(";")))
        krow = known.get(r["key"].lower())
        for p in PROFILES:
            c = counts[p]
            if p in ign:
                c["ignored"] += 1
            elif p in ver:
                c["verified"] += 1
            elif krow is not None and not in_game(krow, p):
                c["not_in_game"] += 1
            else:
                c["unverified"] += 1
    return counts, n


def lines(support: Path = DATA / "odf_support.csv", keys: Path = DATA / "odf_keys.csv"):
    counts, n = progress(support, keys)
    out = [BEGIN, "",
           f"| profile | verified | ignored | not in game | unverified | keys read ({n}) |",
           "|---|---:|---:|---:|---:|---:|"]
    for p in PROFILES:
        c = counts[p]
        out.append(f"| {p} | {c['verified']} | {c['ignored']} | {c['not_in_game']} | {c['unverified']} | {n} |")
    return out + ["", END]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--write", action="store_true", help="replace the table block in docs/data/README.md")
    a = ap.parse_args()
    text = "\n".join(lines())
    if not a.write:
        print(text)
        return
    readme = DATA / "README.md"
    s = readme.read_text()
    i, j = s.find(BEGIN), s.find(END)
    if i < 0 or j < 0:
        sys.exit(f"{readme}: no progress block; regenerate it with tools/data_inventory.py")
    readme.write_text(s[:i] + text + s[j + len(END):])
    print(f"wrote {readme}")


if __name__ == "__main__":
    main()
