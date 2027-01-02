#!/usr/bin/env python3
"""The ODF and config-entry reference data: one hand-edited file per key, checked and rendered here.

Layout (docs/data/README.md has the full description):

- `docs/data/odf/<key>.toml`: one ODF key. `key` (its spelling), then up to two tables:
  `[manual]` (`engine` tags, `kind`, `purpose`: attribution from the modding manual) and
  `[support]` (`status`, `note`, `ignored`, `verified`: STA64's graded support; `status` is one word
  for every game, or a table with one word per game that is not ignored). The file name is
  the normalised key (`norm_key`), with `#` written `@` and `<`/`>` written `{`/`}` (`file_name`).
- `docs/data/cfg/<file>/<entry>.toml`: one entry of a config header (`RTS_CFG.h`, ...): `file`,
  `entry`, `status`, `note`, `ignored`, `verified`. Directory and file names are lower case.
- `docs/data/aip/`, `techtree/`, `events/`, `formations/`: one file per statement of the plan files, tech
  trees, event table, formation files, input map and HUD layout files, with the fields of a config entry
  (`RULE_KINDS`).
- `docs/data/odf_scan.csv`: which game's data knows each key and the value kind seen there, written
  by `tools/data_inventory.py` from the installs (never by hand).

A pull request that changes one key touches only that key's file, so parallel pull requests on
different keys never conflict. The joined key table (`odf_keys.csv`, `odf_keys.md`) and the
progress counts are generated, not committed:

    python3 tools/odf_data.py check                  # validate every file (CI runs this)
    python3 tools/odf_data.py render [--out DIR]     # write odf_keys.csv/.md (default docs/data/generated/)
    python3 tools/odf_data.py import --support S.csv [--support-base B.csv] [--manual ...] [--cfg ...]
                                                     # write key files from old-style CSV rows (the
                                                     # migration; with --*-base only the rows a branch
                                                     # made before the split changed: rebasing it)
"""
import argparse
import csv
import re
import sys
from functools import partial
from pathlib import Path

if sys.version_info < (3, 11):
    sys.exit("tools/odf_data.py needs Python 3.11 or newer (tomllib)")
import tomllib  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "docs" / "data"
ODF_DIR = DATA / "odf"
CFG_DIR = DATA / "cfg"
# Statements of other game files, one record each: {folder: the `file` names its records may carry}.
RULE_KINDS = {"aip": (".aip",), "techtree": (".tt", ".xml"), "events": ("events.dat",), "formations": (".frm",),
              "input": ("Input.map",), "gui": ("gui_*.cfg",)}
SCAN = DATA / "odf_scan.csv"
GENERATED = DATA / "generated"
# Map, sound and text records (docs/data/README.md), same shape as the statements above.
RULE_KINDS.update({"maps": (".bzn", ".mdf", "preview picture"), "sounds": ("sound files", "audio.odf"),
                   "texts": ("string table", "label.map", "objectives")})

PROFILES = ("A1", "A2", "FO3", "FO4", "Roots")
FO_BUILDS = ("FO3", "FO4", "Roots")
STATUSES = ("yes", "partial", "parsed", "no")
GRADES = ("exe", "data", "derived", "bench")
SCAN_COLUMNS = ("key", "A1", "A2", "FO", "kind")
MANUAL_FIELDS = ("engine", "kind", "purpose")
SUPPORT_FIELDS = ("status", "note", "ignored", "verified")
CFG_FIELDS = ("file", "entry") + SUPPORT_FIELDS


class DataError(Exception):
    pass


# ---------------------------------------------------------------- names


def norm_key(k: str) -> str:
    """Join key of the key tables: lower case, digit runs collapsed to `#` (`STA64_` kept)."""
    k = k.lower()
    return k if k.startswith("sta64_") else re.sub(r"\d+", "#", k)


def portable_stem(name: str):
    # Device names are reserved even before an extension. Indexed keys
    # normalise a run of digits to # and then to @.
    base = name.partition(".")[0].lower()
    if name.endswith(".") or re.fullmatch(r"con|prn|aux|nul|(?:com|lpt)[1-9@]", base):
        raise DataError(f"{name!r} is not a portable file name")


def file_name(nk: str) -> str:
    """File name of a normalised key: safe on every OS and in a shell (`#` -> `@`, `<>` -> `{}`)."""
    name = nk.replace("#", "@").replace("<", "{").replace(">", "}")
    if not re.fullmatch(r"[a-z0-9_.@{}=-]+", name):
        raise DataError(f"key {nk!r} has characters no file name rule covers; extend file_name()")
    portable_stem(name)
    return name + ".toml"


def cfg_path(file: str, entry: str, cfg_dir: Path = CFG_DIR) -> Path:
    """`<cfg_dir>/<file>/<entry>.toml`, both lower case."""
    for part in (file, entry):
        if not re.fullmatch(r"[A-Za-z0-9_.]+", part):
            raise DataError(f"config file/entry {part!r} has characters no file name rule covers")
        portable_stem(part)
    return cfg_dir / file.lower() / (entry.lower() + ".toml")


# ---------------------------------------------------------------- cells


def parse_ignored(value, where: str) -> list:
    """`ignored`: profiles where the key has no effect in the original and STA64 takes nothing."""
    if isinstance(value, str):  # old-style `;`-joined cell
        value = [g for g in value.split(";") if g]
    if not isinstance(value, list):
        raise DataError(f"{where}: ignored must be a list of profiles")
    for g in value:
        if g not in PROFILES:
            raise DataError(f"{where}: bad ignored profile {g!r} (use {', '.join(PROFILES)})")
    if len(set(value)) != len(value):
        raise DataError(f"{where}: ignored lists a profile twice")
    return [g for g in PROFILES if g in value]


def parse_verified(value, where: str) -> dict:
    """`verified`: per profile how the rule was checked, {profile: grade}."""
    if isinstance(value, str):  # old-style cell `A1:exe;A2:exe;FO3:derived`
        out = {}
        for part in filter(None, value.split(";")):
            game, _, grade = part.partition(":")
            if game in out:
                raise DataError(f"{where}: verified names {game} twice")
            out[game] = grade
        value = out
    if not isinstance(value, dict):
        raise DataError(f"{where}: verified must be a table of profile = grade")
    for game, grade in value.items():
        if game not in PROFILES or grade not in GRADES:
            raise DataError(f"{where}: bad verified entry {game} = {grade!r} "
                            f"(use <{'|'.join(PROFILES)}> = <{'|'.join(GRADES)}>)")
    return {g: value[g] for g in PROFILES if g in value}


def parse_status(value, ignored: list, where: str):
    """`status`: one word for every game, or {profile: word} for each profile not in `ignored`.

    Returns (overall, per_game). `per_game` holds a word for every profile not ignored; `overall` is
    the one word the key table and the counts use (`overall_status`)."""
    live = [g for g in PROFILES if g not in ignored]
    if isinstance(value, str):
        if value not in STATUSES:
            raise DataError(f"{where}: bad status {value!r} (use {', '.join(STATUSES)})")
        return value, {g: value for g in live}
    if not isinstance(value, dict):
        raise DataError(f"{where}: status must be a word ({', '.join(STATUSES)}) "
                        "or a table of profile = word")
    if not live:
        raise DataError(f"{where}: every profile is in `ignored`, so status must be one word, not a table")
    if not value:
        raise DataError(f"{where}: status table is empty (name every profile not in `ignored`, "
                        "or use one word)")
    for game, word in value.items():
        if game not in PROFILES or word not in STATUSES:
            raise DataError(f"{where}: bad status entry {game} = {word!r} "
                            f"(use <{'|'.join(PROFILES)}> = <{'|'.join(STATUSES)}>)")
        if game in ignored:
            raise DataError(f"{where}: status names {game}, which is in `ignored` (leave it out)")
    missing = [g for g in live if g not in value]
    if missing:
        raise DataError(f"{where}: status table lacks {', '.join(missing)} "
                        "(name every profile not in `ignored`)")
    per_game = {g: value[g] for g in live}
    return overall_status(per_game), per_game


def overall_status(per_game: dict) -> str:
    """One word for a key graded per game: the common word when every game agrees; else `partial`
    when some game applies it (`yes` or `partial`: applied for some profiles only), else `parsed`
    (read somewhere, applied nowhere)."""
    words = set(per_game.values())
    if not words:
        raise DataError("overall_status needs at least one game")
    if len(words) == 1:
        return words.pop()
    if words & {"yes", "partial"}:
        return "partial"
    return "parsed"


def games_text(sup) -> str:
    """`A1:no;A2:yes;...` for a key graded per game whose games differ; empty when they agree."""
    per_game = (sup or {}).get("games") or {}
    if len(set(per_game.values())) < 2:
        return ""
    return ";".join(f"{g}:{per_game[g]}" for g in PROFILES if g in per_game)


def ignored_text(games) -> str:
    return ";".join(g for g in PROFILES if g in games)


def verified_text(ver: dict) -> str:
    return ";".join(f"{g}:{ver[g]}" for g in PROFILES if g in ver)


# ---------------------------------------------------------------- TOML out


def toml_str(s: str) -> str:
    out = ['"']
    for ch in s:
        if ch == '"':
            out.append('\\"')
        elif ch == "\\":
            out.append("\\\\")
        elif ch == "\t":
            out.append("\\t")
        elif ord(ch) < 0x20 or ord(ch) == 0x7F:
            out.append(f"\\u{ord(ch):04X}")
        else:
            out.append(ch)
    return "".join(out) + '"'


def support_lines(sup: dict) -> list:
    per_game = sup.get("games") or {}
    if len(set(per_game.values())) > 1:
        out = ["status = { " + ", ".join(f"{g} = {toml_str(w)}" for g, w in per_game.items()) + " }"]
    else:
        out = [f"status = {toml_str(sup['status'])}"]
    if sup.get("note"):
        out.append(f"note = {toml_str(sup['note'])}")
    if sup.get("ignored"):
        out.append("ignored = [" + ", ".join(toml_str(g) for g in sup["ignored"]) + "]")
    if sup.get("verified"):
        out.append("verified = { " + ", ".join(f"{g} = {toml_str(v)}" for g, v in sup["verified"].items()) + " }")
    return out


def key_text(entry: dict) -> str:
    lines = [f"key = {toml_str(entry['key'])}"]
    if entry.get("manual") is not None:
        lines += ["", "[manual]"]
        for f in MANUAL_FIELDS:
            if entry["manual"].get(f):
                lines.append(f"{f} = {toml_str(entry['manual'][f])}")
    if entry.get("support") is not None:
        lines += ["", "[support]"] + support_lines(entry["support"])
    return "\n".join(lines) + "\n"


def cfg_text(entry: dict) -> str:
    lines = [f"file = {toml_str(entry['file'])}", f"entry = {toml_str(entry['entry'])}"]
    return "\n".join(lines + support_lines(entry)) + "\n"


# ---------------------------------------------------------------- loading


def check_support(sup: dict, where: str) -> dict:
    unknown = set(sup) - set(SUPPORT_FIELDS)
    if unknown:
        raise DataError(f"{where}: unknown field(s) {', '.join(sorted(unknown))} in [support]")
    note = sup.get("note", "")
    if not isinstance(note, str):
        raise DataError(f"{where}: note must be a string")
    ignored = parse_ignored(sup.get("ignored", []), where)
    status, games = parse_status(sup.get("status"), ignored, where)
    return dict(status=status, games=games, note=note, ignored=ignored,
                verified=parse_verified(sup.get("verified", {}), where))


def load_keys(odf_dir: Path = ODF_DIR) -> dict:
    """{normalised key: dict(key, manual (dict or None), support (dict or None), path)}."""
    out = {}
    errors = []
    for path in sorted(odf_dir.glob("*.toml")):
        try:
            try:
                d = tomllib.loads(path.read_text(encoding="utf-8"))
            except tomllib.TOMLDecodeError as e:
                raise DataError(f"{path}: {e}")
            unknown = set(d) - {"key", "manual", "support"}
            if unknown:
                raise DataError(f"{path}: unknown field(s) {', '.join(sorted(unknown))}")
            key = d.get("key")
            if not isinstance(key, str) or not key:
                raise DataError(f"{path}: no `key`")
            nk = norm_key(key)
            if path.name != file_name(nk):
                raise DataError(f"{path}: key {key!r} belongs in {file_name(nk)}")
            if "manual" not in d and "support" not in d:
                raise DataError(f"{path}: neither [manual] nor [support]")
            manual = d.get("manual")
            if manual is not None:
                unknown = set(manual) - set(MANUAL_FIELDS)
                if unknown:
                    raise DataError(f"{path}: unknown field(s) {', '.join(sorted(unknown))} in [manual]")
                if not all(isinstance(v, str) for v in manual.values()):
                    raise DataError(f"{path}: [manual] values must be strings")
                manual = {f: manual.get(f, "") for f in MANUAL_FIELDS}
            support = d.get("support")
            if support is not None:
                support = check_support(support, str(path))
            out[nk] = dict(key=key, manual=manual, support=support, path=path)
        except DataError as e:
            errors.append(str(e))
    if errors:
        raise DataError("\n".join(errors))
    return out


def load_cfg(cfg_dir: Path = CFG_DIR) -> list:
    out, errors = [], []
    for path in sorted(cfg_dir.glob("*/*.toml")):
        try:
            try:
                d = tomllib.loads(path.read_text(encoding="utf-8"))
            except tomllib.TOMLDecodeError as e:
                raise DataError(f"{path}: {e}")
            unknown = set(d) - set(CFG_FIELDS)
            if unknown:
                raise DataError(f"{path}: unknown field(s) {', '.join(sorted(unknown))}")
            for f in ("file", "entry"):
                if not isinstance(d.get(f), str) or not d[f]:
                    raise DataError(f"{path}: no `{f}`")
            want = cfg_path(d["file"], d["entry"], cfg_dir)
            if path != want:
                raise DataError(f"{path}: entry belongs in {want}")
            sup = check_support({k: v for k, v in d.items() if k in SUPPORT_FIELDS}, str(path))
            out.append(dict(file=d["file"], entry=d["entry"], **sup))
        except DataError as e:
            errors.append(str(e))
    if errors:
        raise DataError("\n".join(errors))
    return out


def load_rules(kind: str, data: Path = DATA) -> list:
    """The records of `docs/data/<kind>/<entry>.toml`: the fields of a config entry, one folder per file kind."""
    out, errors = [], []
    for path in sorted((data / kind).rglob("*")):
        if path.is_dir():
            continue
        try:
            try:
                d = tomllib.loads(path.read_text(encoding="utf-8"))
            except (tomllib.TOMLDecodeError, UnicodeDecodeError) as e:
                raise DataError(f"{path}: {e}")
            unknown = set(d) - set(CFG_FIELDS)
            if unknown:
                raise DataError(f"{path}: unknown field(s) {', '.join(sorted(unknown))}")
            if d.get("file") not in RULE_KINDS[kind]:
                raise DataError(f"{path}: `file` must be {' or '.join(RULE_KINDS[kind])}")
            entry = d.get("entry")
            if not isinstance(entry, str) or not re.fullmatch(r"[A-Za-z0-9_]+(\.[A-Za-z0-9_]+)*", entry):
                raise DataError(f"{path}: `entry` must be a name, parts joined by `.`")
            portable_stem(entry)
            want = data / kind / (entry.lower() + ".toml")
            if path != want:
                raise DataError(f"{path}: entry belongs in {want}")
            if not d.get("note"):
                raise DataError(f"{path}: no `note` (say what the statement does)")
            sup = check_support({k: v for k, v in d.items() if k in SUPPORT_FIELDS}, str(path))
            out.append(dict(file=d["file"], entry=entry, **sup))
        except DataError as e:
            errors.append(str(e))
    if not errors and not out:
        errors.append(f"{data / kind}: no records")
    if errors:
        raise DataError("\n".join(errors))
    return out


def load_scan(path: Path = SCAN) -> dict:
    """{normalised key: dict(key, A1, A2, FO (each '1' or '0'), kind)} from the install scan."""
    out = {}
    with open(path, newline="", encoding="utf-8") as fh:
        rows = list(csv.reader(fh))
    if not rows or tuple(rows[0]) != SCAN_COLUMNS:
        raise DataError(f"{path}: header must be {','.join(SCAN_COLUMNS)}")
    for n, r in enumerate(rows[1:], 2):
        if len(r) != len(SCAN_COLUMNS):
            raise DataError(f"{path}:{n}: {len(r)} columns, the header has {len(SCAN_COLUMNS)}")
        d = dict(zip(SCAN_COLUMNS, r))
        if any(d[g] not in ("0", "1") for g in ("A1", "A2", "FO")):
            raise DataError(f"{path}:{n}: game columns are 0 or 1")
        nk = norm_key(d["key"])
        if nk in out:
            raise DataError(f"{path}:{n}: {d['key']} twice")
        out[nk] = d
    return out


def write_scan(scan: dict, path: Path = SCAN):
    """scan: {normalised key: dict(key, A1, A2, FO, kind)}; sorted by key, LF line ends."""
    with open(path, "w", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh, lineterminator="\n")
        w.writerow(SCAN_COLUMNS)
        for nk in sorted(scan, key=lambda k: (scan[k]["key"].lower(), scan[k]["key"])):
            w.writerow([scan[nk][c] for c in SCAN_COLUMNS])


# ---------------------------------------------------------------- the joined table


# Scanned spellings that are instances of a template key: `<race>RaceIcon(H)` belongs to the
# `<factionname>RaceIcon(H)` file. The scan row joins that file and adds no row of its own.
TEMPLATE_SPELLINGS = re.compile(r"^.+(raceiconh?)$")


def template_of(nk: str, keys: dict):
    """The normalised template key a scanned spelling belongs to, or None (a key with a file of its own wins)."""
    m = TEMPLATE_SPELLINGS.match(nk)
    if not m or nk in keys:
        return None
    t = "<factionname>" + m.group(1)
    return t if t in keys and t != nk else None


def fold_templates(scan: dict, keys: dict) -> dict:
    """The scan with every template spelling merged into its template's row (a game that knows any spelling knows the key)."""
    out = {}
    for nk, d in scan.items():
        t = template_of(nk, keys)
        if t is None:
            out.setdefault(nk, d)
            continue
        cur = out.get(t) or scan.get(t) or dict(key=keys[t]["key"], A1="0", A2="0", FO="0", kind=d["kind"])
        out[t] = dict(cur, **{g: "1" if "1" in (cur[g], d[g]) else "0" for g in ("A1", "A2", "FO")})
    return out


KEY_COLUMNS = ["key", "A1", "A2", "FO", "EXT", "kind", "purpose", "sta64", "sta64_note", "ignored", "sta64_games"]


def key_rows(keys: dict = None, scan: dict = None) -> list:
    """One row per key (KEY_COLUMNS), joining the scan, the manual attribution and STA64's support.

    Game columns: `1` the key exists there (scan, or the manual's engine tags for A2 and FO), `4`
    Fleet Operations 4.0 only, `?` the manual is unsure, `0` not known, `x` a known key that has no
    effect in that game and is ignored by STA64 (FO: only when every Fleet Operations build ignores it).
    `sta64` is the overall status, `sta64_games` the per-game words (`A1:no;A2:yes`) when they differ."""
    keys = load_keys() if keys is None else keys
    scan = fold_templates(load_scan() if scan is None else scan, keys)
    rows = []
    for nk in sorted(set(scan) | set(keys)):
        sc, ent = scan.get(nk), keys.get(nk)
        mn = ent["manual"] if ent else None
        sup = ent["support"] if ent else None
        flags = {g: (sc[g] if sc else "0") for g in ("A1", "A2", "FO")}
        tags = set(mn["engine"].split(";")) if mn else set()
        for g in ("A2", "FO"):
            if flags[g] == "0":
                flags[g] = "1" if g in tags else ("?" if g + "?" in tags else "0")
        if flags["FO"] == "0" and ("FO4" in tags or "FO4?" in tags):
            flags["FO"] = "4"
        flags["EXT"] = "1" if "EXT" in tags else ("?" if "EXT?" in tags else "0")
        # Spelling: the manual's, else the scan's, else the normalised key (support rows are normalised).
        name = ent["key"] if mn else (sc["key"] if sc else nk)
        kind = mn["kind"] if mn and mn["kind"] else (sc["kind"] if sc else "")
        st, note, ignored = (sup["status"], sup["note"], set(sup["ignored"])) if sup else ("no", "", set())
        for g in ("A1", "A2"):
            if flags[g] == "1" and g in ignored:
                flags[g] = "x"
        fo_present = flags["FO"] == "1" or "FO4" in tags or (sc is not None and sc["FO"] == "4")
        if fo_present and set(FO_BUILDS) <= ignored:
            flags["FO"] = "x"
        rows.append([name, flags["A1"], flags["A2"], flags["FO"], flags["EXT"], kind,
                     mn["purpose"] if mn else "", st, note, ignored_text(ignored), games_text(sup)])
    rows.sort(key=lambda r: r[0].lower())
    return rows


def md_cell(s) -> str:
    return str(s).replace("|", "\\|").replace("\n", " ")


def status_breakdown(games: str) -> str:
    """`A1:no;A2:yes;FO3:yes` -> `A1 no; A2, FO3 yes` (games grouped by word, in profile order)."""
    by_word = {}
    for part in filter(None, games.split(";")):
        g, _, w = part.partition(":")
        by_word.setdefault(w, []).append(g)
    return "; ".join(f"{', '.join(gs)} {w}" for w, gs in by_word.items())


def status_cell(overall: str, games: str) -> str:
    return f"{overall} ({status_breakdown(games)})" if games else overall


def keys_md(rows) -> list:
    lines = [
        "# ODF keys",
        "",
        "Every ODF key known from the game-data scan or the modding-manual inventory, one row per key.",
        "Digit runs are collapsed to `#` (`weapon#Name`, `buildItem#`). Game columns: `1` the key",
        "exists there, `4` Fleet Operations 4.0 only, `?` the source is unsure, `.` not known, `x` the key",
        "exists there but has no effect, and STA64 ignores it (FO: in every Fleet Operations",
        "build; a key ignored in some builds only names them in the note, e.g. `x: Roots`). *EXT* is the",
        "A2FOExtensions engine extension. *STA64* is graded from code review (the `[support]` table of",
        "the key's file in `docs/data/odf/`): `yes` read and applied, `partial` applied with limits,",
        "`parsed` read into a typed value but nothing uses it yet, `no` not read. A `no` without `x`",
        "is not implemented yet; with `x` it is the original's behaviour. A key graded per game whose",
        "games differ shows the overall word and the per-game words, e.g. `partial (A1 no; A2, FO3, FO4,",
        "Roots yes)`; the overall word is `partial` when some game applies the key, else `parsed`.",
        "Generated by `tools/odf_data.py render`; edit the key files in `docs/data/odf/`, not this file.",
        "",
        "| key | A1 | A2 | FO | EXT | kind | STA64 | note | purpose |",
        "|---|:-:|:-:|:-:|:-:|---|---|---|---|",
    ]
    for r in rows:
        f = [("." if x == "0" else x) for x in r[1:5]]
        partial = r[9] and r[3] not in ("0", "x") and any(g in r[9].split(";") for g in FO_BUILDS)
        note = (f"x: {r[9]}. " if partial else "") + r[8]
        lines.append(f"| `{md_cell(r[0])}` | " + " | ".join(f)
                     + f" | {md_cell(r[5])} | {status_cell(r[7], r[10])} | {md_cell(note.strip())} | {md_cell(r[6])} |")
    return lines


def render(out: Path = GENERATED, keys: dict = None, scan: dict = None):
    """Write odf_keys.csv and odf_keys.md (and the progress table) into `out`."""
    import odf_progress  # noqa: E402 (same folder)

    keys = load_keys() if keys is None else keys
    rows = key_rows(keys, scan)
    out.mkdir(parents=True, exist_ok=True)
    with open(out / "odf_keys.csv", "w", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh)
        w.writerow(KEY_COLUMNS)
        w.writerows(rows)
    (out / "odf_keys.md").write_text("\n".join(keys_md(rows)) + "\n", encoding="utf-8", newline="\n")
    (out / "progress.md").write_text("\n".join(odf_progress.lines(keys, rows)) + "\n", encoding="utf-8", newline="\n")
    return rows


# ---------------------------------------------------------------- import (old-style CSV rows)


def read_csv(path: Path, columns) -> list:
    with open(path, newline="", encoding="utf-8") as fh:
        rows = list(csv.reader(fh))
    if not rows:
        return []
    head = rows[0]
    if not set(columns) <= set(head):
        raise DataError(f"{path}: header {head} lacks {set(columns) - set(head)}")
    out = []
    for n, r in enumerate(rows[1:], 2):
        if len(r) != len(head):
            raise DataError(f"{path}:{n}: {len(r)} columns, the header has {len(head)} "
                            "(an unquoted comma in a cell?)")
        out.append(dict(zip(head, r)))
    return out


def changed_rows(path: Path, columns, base: Path = None, ident=lambda r: r["key"]) -> list:
    """Rows of an old-style CSV; with `base` (the same file as it was where the branch started), only
    the rows added or changed since, so a rebased branch does not undo what main changed meanwhile."""
    rows = read_csv(path, columns)
    if base is None:
        return rows
    before = {ident(r): r for r in read_csv(base, columns)}
    return [r for r in rows if before.get(ident(r)) != r]


def import_csv(support: Path = None, manual: Path = None, cfg: Path = None,
               odf_dir: Path = ODF_DIR, cfg_dir: Path = CFG_DIR, bases: dict = None) -> int:
    """Write the rows of old-style `odf_support.csv` / `odf_manual.csv` / `cfg_support.csv` files into
    the per-key files, replacing the section each row covers. Other keys are left alone. `bases`
    ({"support"|"manual"|"cfg": path}) limits each file to the rows changed since that base."""
    bases = bases or {}
    existing = {}
    if odf_dir.exists():
        for path in odf_dir.glob("*.toml"):
            d = tomllib.loads(path.read_text(encoding="utf-8"))
            existing[norm_key(d["key"])] = d
    changed = set()
    if manual:
        for r in changed_rows(manual, ("key", "engine", "kind", "purpose"), bases.get("manual")):
            nk = norm_key(r["key"])
            d = existing.setdefault(nk, {})
            d["key"] = r["key"]  # the manual's spelling wins
            d["manual"] = {f: r[f] for f in MANUAL_FIELDS}
            changed.add(nk)
    if support:
        for r in changed_rows(support, ("key", "status", "note"), bases.get("support")):
            nk = norm_key(r["key"])
            if nk != r["key"].lower():
                raise DataError(f"{support}: key {r['key']!r} is not normalised ({nk})")
            d = existing.setdefault(nk, {})
            d.setdefault("key", r["key"])
            d["support"] = check_support({f: r.get(f, "") for f in SUPPORT_FIELDS}, f"{support}: {r['key']}")
            changed.add(nk)
    odf_dir.mkdir(parents=True, exist_ok=True)
    for nk in sorted(changed):
        d = existing[nk]
        entry = dict(key=d["key"], manual=d.get("manual"),
                     support=check_support({f: v for f, v in d["support"].items() if f in SUPPORT_FIELDS}, nk)
                     if d.get("support") is not None else None)
        (odf_dir / file_name(nk)).write_text(key_text(entry), encoding="utf-8", newline="\n")
    n = len(changed)
    if cfg:
        for r in changed_rows(cfg, ("file", "entry", "status", "note"), bases.get("cfg"),
                              ident=lambda r: (r["file"], r["entry"])):
            sup = check_support({f: r.get(f, "") for f in SUPPORT_FIELDS}, f"{cfg}: {r['entry']}")
            path = cfg_path(r["file"], r["entry"], cfg_dir)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(cfg_text(dict(file=r["file"], entry=r["entry"], **sup)), encoding="utf-8", newline="\n")
            n += 1
    return n


# ---------------------------------------------------------------- main


def check_line_endings(odf_dir=ODF_DIR, cfg_dir=CFG_DIR, data=DATA):
    rules = (path for kind in RULE_KINDS for path in (data / kind).glob("*.toml"))
    for files in (odf_dir.glob("*.toml"), cfg_dir.glob("*/*.toml"), rules):
        for path in sorted(files):
            if b"\r" in path.read_bytes():
                yield f"{path}: use LF line endings, found CR or CRLF"


def check() -> list:
    """Every problem found, as messages (empty when the data is consistent)."""
    problems = []
    problems.extend(check_line_endings())
    for fn in (load_keys, load_cfg, load_scan, *(partial(load_rules, kind) for kind in RULE_KINDS)):
        try:
            fn()
        except (DataError, OSError) as e:
            problems += str(e).splitlines()
    if not problems:
        cfgs = load_cfg()
        seen = set()
        for c in cfgs:
            k = (c["file"].lower(), c["entry"].lower())
            if k in seen:
                problems.append(f"config entry {c['file']}:{c['entry']} twice")
            seen.add(k)
    return problems


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("check", help="validate the key files, config entries and the scan")
    p = sub.add_parser("render", help="write odf_keys.csv, odf_keys.md and progress.md")
    p.add_argument("--out", default=str(GENERATED))
    p = sub.add_parser("import", help="write key files from old-style CSV rows")
    p.add_argument("--support", help="an odf_support.csv")
    p.add_argument("--manual", help="an odf_manual.csv")
    p.add_argument("--cfg", help="a cfg_support.csv")
    for f in ("support", "manual", "cfg"):
        p.add_argument(f"--{f}-base", help=f"the --{f} file where the branch started: import only rows changed since")
    a = ap.parse_args()
    try:
        if a.cmd == "check":
            problems = check()
            for m in problems:
                print(m, file=sys.stderr)
            if problems:
                sys.exit(1)
            print(f"ok: {len(load_keys())} ODF keys, {len(load_cfg())} config entries, "
                  f"{sum(len(load_rules(kind)) for kind in RULE_KINDS)} statements of other files, {len(load_scan())} scanned keys")
        elif a.cmd == "render":
            rows = render(Path(a.out))
            print(f"wrote {a.out}/odf_keys.csv, odf_keys.md, progress.md ({len(rows)} keys)")
        elif a.cmd == "import":
            n = import_csv(Path(a.support) if a.support else None, Path(a.manual) if a.manual else None,
                           Path(a.cfg) if a.cfg else None,
                           bases={f: Path(getattr(a, f + "_base")) for f in ("support", "manual", "cfg")
                                  if getattr(a, f + "_base")})
            print(f"wrote {n} files")
    except DataError as e:
        sys.exit(str(e))


if __name__ == "__main__":
    main()
