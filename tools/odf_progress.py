#!/usr/bin/env python3
"""Per-profile progress of the ODF fidelity work, from the data files alone.

Reads the key files in `docs/data/odf/` (status, `ignored`, `verified` of their `[support]` table)
and the joined key table `tools/odf_data.py` builds (which games know a key), and counts, per
profile, the keys STA64 reads (status yes, partial or parsed) by their state in that profile. Each
key falls in exactly one column, tested in this order:

- ignored: the profile is in the key's `ignored` list (no effect in that game, STA64 takes nothing);
- verified: the profile has a grade in `verified` (`exe`, `data`, `derived` or `bench`);
- not in game: no data scan of that game knows the key;
- unverified: none of the above.

A second table counts, per profile, the keys that game knows by their status in that game: the
per-game word of a key graded per game, the one word otherwise, *ignored* where the profile is in
`ignored`, and `no` for a key without a `[support]` table.

    python3 tools/odf_progress.py            # print the tables

The counts are not committed (every pull request would change them); `tools/odf_data.py render`
also writes them to `docs/data/generated/progress.md`, and the handbook build shows them.
"""
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import odf_data  # noqa: E402

PROFILES = odf_data.PROFILES
READ = ("yes", "partial", "parsed")
STATUSES = odf_data.STATUSES


def in_game(row: list, profile: str) -> bool:
    """Whether the data scan knows the key in that profile (game columns of the joined table)."""
    a1, a2, fo = row[1], row[2], row[3]
    if profile == "A1":
        return a1 in ("1", "?", "x")
    if profile == "A2":
        return a2 in ("1", "?", "x")
    if profile == "FO4":
        return fo in ("1", "4", "?", "x")
    return fo in ("1", "?", "x")  # FO3 and Roots: not the keys of FO 4.0 only


def progress(keys: dict = None, rows: list = None):
    """{profile: dict(verified, ignored, not_in_game, unverified)} and the count of keys read."""
    keys = odf_data.load_keys() if keys is None else keys
    rows = odf_data.key_rows(keys) if rows is None else rows
    known = {odf_data.norm_key(r[0]): r for r in rows}
    counts = {p: dict(verified=0, ignored=0, not_in_game=0, unverified=0) for p in PROFILES}
    n = 0
    for nk, ent in keys.items():
        sup = ent["support"]
        if not sup or sup["status"] not in READ:
            continue
        n += 1
        krow = known.get(nk)
        for p in PROFILES:
            c = counts[p]
            if p in sup["ignored"]:
                c["ignored"] += 1
            elif p in sup["verified"]:
                c["verified"] += 1
            elif krow is not None and not in_game(krow, p):
                c["not_in_game"] += 1
            else:
                c["unverified"] += 1
    return counts, n


def per_game(keys: dict = None, rows: list = None) -> dict:
    """{profile: {yes, partial, parsed, no, ignored: count}} over the keys each game knows."""
    keys = odf_data.load_keys() if keys is None else keys
    rows = odf_data.key_rows(keys) if rows is None else rows
    counts = {p: dict.fromkeys(STATUSES + ("ignored",), 0) for p in PROFILES}
    for row in rows:
        ent = keys.get(odf_data.norm_key(row[0]))
        sup = ent["support"] if ent else None
        for p in PROFILES:
            if not in_game(row, p):
                continue
            if sup and p in sup["ignored"]:
                counts[p]["ignored"] += 1
            else:
                counts[p][status_in(sup, p)] += 1
    return counts


def status_in(sup, profile: str) -> str:
    """The key's status in one profile not in its `ignored` list (`no` without a [support] table)."""
    if not sup:
        return "no"
    return (sup.get("games") or {}).get(profile, sup["status"])


def lines(keys: dict = None, rows: list = None) -> list:
    """Markdown: keys per STA64 status, keys ignored somewhere, and the per-profile progress table."""
    keys = odf_data.load_keys() if keys is None else keys
    rows = odf_data.key_rows(keys) if rows is None else rows
    nstat = Counter(r[7] for r in rows)
    nign = sum(1 for r in rows if r[9])
    counts, n = progress(keys, rows)
    out = ["| status | keys |", "|---|---:|"]
    out += [f"| {s} | {nstat[s]} |" for s in READ]
    out += ["", f"{nign} keys have no effect in at least one of the original games and are ignored there on purpose.",
            "", f"| profile | verified | ignored | not in game | unverified | keys read ({n}) |",
            "|---|---:|---:|---:|---:|---:|"]
    for p in PROFILES:
        c = counts[p]
        out.append(f"| {p} | {c['verified']} | {c['ignored']} | {c['not_in_game']} | {c['unverified']} | {n} |")
    games = per_game(keys, rows)
    out += ["", "Status per game, over the keys that game knows:", "",
            "| profile | yes | partial | parsed | no | ignored | keys |", "|---|---:|---:|---:|---:|---:|---:|"]
    for p in PROFILES:
        c = games[p]
        out.append(f"| {p} | " + " | ".join(str(c[s]) for s in STATUSES + ("ignored",)) + f" | {sum(c.values())} |")
    return out


def main():
    try:
        print("\n".join(lines()))
    except odf_data.DataError as e:
        sys.exit(str(e))


if __name__ == "__main__":
    main()
