"""Join existing compatibility records. Run without arguments for counts or with --json for the inventory."""
import argparse
import csv
import json
import re
import tomllib
from collections import Counter
from pathlib import Path

import asset_data
import doc_fragments
import odf_data


ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs"
STATES = (
    "Fully implemented and verified", "Implemented but awaiting verification", "Partially implemented",
    "Missing", "Incorrectly implemented", "Intentionally unsupported", "Obsolete or unnecessary in STA64",
    "Insufficient evidence",
)
GUIDE_STATES = {
    "Implemented but requires manual verification": STATES[1],
    "Implemented incorrectly": STATES[4],
    "Not applicable to STA64": STATES[6],
    "Superseded by an equivalent native implementation": STATES[6],
}
HOOK_REFERENCE = "https://github.com/TamsynnImogen/FleetOps/tree/58f3c85fe923a459968a7902f6c12331981c5a66/systems/"
AREAS = """ai build configuration damage experience extensions factions filesystem map_objects missions movement
networking objects_creation objects_lifetime odf ordnance rendering repair research resources save_load
special_weapons sprites startup targeting techtrees ui weapons wireframes""".split()


def rows(name):
    with (DATA / name).open(encoding="utf-8", newline="") as file:
        return list(csv.DictReader(file))


def indexed(records):
    result = {}
    for row in records:
        key = row["ID"]
        if not key or key in result:
            raise ValueError(f"missing or duplicate ID {key!r}")
        result[key] = row
    return result


def recorded_rules():
    """Historical observations, including superseded rules and independently graded profiles."""
    result = []
    for path in doc_fragments.fragments(doc_fragments.BEHAVIOUR_DIR):
        lines = path.read_text(encoding="utf-8").splitlines()
        table = False
        for number, line in enumerate(lines, 1):
            if line.startswith("| key / rule |"):
                table = True
                continue
            if not line.startswith("|"):
                table = False
            if not table or re.fullmatch(r"[ |:-]+", line):
                continue
            parts = [cell.strip() for cell in re.split(r"(?<!\\)\|", line.strip()[1:-1])]
            if len(parts) == 5:
                rule, profiles, before, after, evidence = parts
                result.append(dict(rule=rule, profiles=profiles, before=before, after=after,
                                   reason=evidence, source=f"{path.relative_to(ROOT)}:{number}"))
    return result


def mounted_classes():
    """Read the committed class census; its STA64 column only detects source literals."""
    path = DATA / "data/odf_classes.md"
    classes = {}
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if line.startswith("| classLabel |"):
            hosts = [v.strip() for v in line.split("|")[2:-4]]
        elif line.startswith("| `"):
            label, *columns = [v.strip() for v in re.split(r"(?<!\\)\|", line.strip("|"))]
            values, literal, nkeys, top = columns[:-3], *columns[-3:]
            counts = {host: int(value) for host, value in zip(hosts, values, strict=True) if value != "·"}
            classes[label.strip("`")] = dict(mounted_definitions=counts, keys=int(nkeys),
                most_used=re.findall(r"`([^`]+)`", top), source_literal=literal == "✓",
                source=f"{path.relative_to(ROOT)}:{number}")
    return classes


def subsystem_index(hooks, operations):
    result = {area: dict(source=HOOK_REFERENCE + area, named_operations=[],
                        rows=[key for key, row in hooks.items() if row["Area"] == area])
              for area in AREAS}
    for row in operations:
        area = row["Area"]
        name = row["Named operation"]
        if area not in result or not name:
            raise ValueError(f"invalid hook reference: {row}")
        names = result[area]["named_operations"]
        if name in names:
            raise ValueError(f"duplicate reference in {area}: {name}")
        names.append(name)
    return result


def host_profiles(hooks, extensions):
    """Keep source attribution explicit when a data line or a module has ambiguous ancestry."""
    profiles = {
        "A1": "Armada I", "A2": "Armada II", "FO3": "Fleet Operations 3.x",
        "FO4": "Fleet Operations 4", "Evolution": "Evolution", "Roots": "Roots",
        "A2FO": "A2FOExtensions", "Native": "STA64 Native",
    }
    return {key: dict(name=name,
                      key_grade_column=key if key in {"A1", "A2", "FO3", "FO4", "Roots"} else None,
                      hook_rows=[i for i, r in hooks.items() if key in r["Profiles"].split()],
                      extension_rows=[r["id"] for r in extensions] if key == "A2FO" else [])
            for key, name in profiles.items()}


def release_mounts():
    """Join observed startup decisions to the existing release reservations."""
    with (DATA / "asset-version-reservations.toml").open("rb") as file:
        releases = {row["name"]: row for row in tomllib.load(file)["release"]}
    results = []
    for row in rows("data/fleetops_host_observations.csv"):
        release = releases[row["Release"]]
        results.append(dict(release=release["name"], asset_target=release["asset_version"],
                            reserved_profile=release["profile"], observed_profile=row["Observed rules"],
                            detection=row["Detection step"], packages_version=row["Packages version"] or None,
                            issue=row["Verification issue"]))
    return results


def inventory():
    base = indexed(rows("A2FO_COMPATIBILITY.csv"))
    guide = indexed(rows("A2FO_GUIDE.csv"))
    if base.keys() - guide.keys():
        raise ValueError("guide missing source rows")
    extensions = []
    for key, entry in guide.items():
        original = base.get(key, {})
        status = GUIDE_STATES.get(entry["Status"], entry["Status"])
        # Keep the historical grades and exact citations available alongside the current grade.
        extensions.append(dict(id=f"a2fo-{key}", name=entry["Feature"], status=status,
                               guide=entry, source=original))
    hooks = indexed(rows("data/fleetops.csv"))
    for key, row in hooks.items():
        if row["Area"] not in AREAS:
            raise ValueError(f"{key}: unknown research area")
        for field in ("Implementation", "Evidence"):
            if not (ROOT / row[field]).exists():
                raise ValueError(f"{key}: missing {field}: {row[field]}")
    def counts(grades):
        count = Counter(grades)
        if unknown := count.keys() - set(STATES):
            raise ValueError(f"unknown statuses: {sorted(unknown)}")
        return {status: count[status] for status in STATES}

    # A key can contribute to several behaviours. Preserve its own independent
    # per-game support and evidence fields instead of voting on functional parity.
    keys = []
    for row in odf_data.load_keys().values():
        keys.append(dict(key=row["key"], attribution=row["manual"], support=row["support"],
                         source=str(row["path"].relative_to(ROOT))))
    areas = subsystem_index(hooks, rows("data/fleetops_entry_points.csv"))
    classes = mounted_classes()
    loader_rows = indexed([{**row, "ID": row["Family"]} for row in rows("data/fleetops_loaders.csv")])
    reference = HOOK_REFERENCE.removesuffix("systems/") + "notes/clean-baseline/"
    loaders = {label: dict(row, source=reference + row["Source directory"] + "/README.md",
                           mounted_class=label if label in classes else None)
               for label, row in loader_rows.items()}
    return dict(counts=dict(a2fo=counts(row["status"] for row in extensions),
                            fleetops=counts(row["Status"] for row in hooks.values())),
                extension_behaviours=extensions, extension_fields=rows("A2FO_FIELDS.csv"),
                fleetops_behaviours=list(hooks.values()), recorded_rules=recorded_rules(),
                host_profiles=host_profiles(hooks, extensions), release_mounts=release_mounts(), mounted_classes=classes,
                named_loaders=loaders, subsystem_leads=areas, odf=keys, config=odf_data.load_cfg(), assets=asset_data.load())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    report = inventory()
    print(json.dumps(report if args.json else report["counts"], indent=2, ensure_ascii=False))
