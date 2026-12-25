"""Check the resolved Cargo graph for Bevy outside the client crates and the shell.

Read Cargo metadata (format version 1) on stdin. See ADR 0018 for invocation.
Cargo package IDs distinguish multiple versions and renamed dependencies.
"""

import argparse
import json
import sys
from collections import deque


def bevy(name):
    return name == "bevy" or name.startswith("bevy_")


def audit(metadata):
    """Return each client's inventory and the shortest offending paths."""
    names = {p["id"]: p["name"] for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    inventory = {}
    errors = []
    for root in metadata["workspace_members"]:
        name = names[root]
        client = name in ("sta64", "sta64_render", "sta64_shared", "sta64_ui") or (name == "sta_tools" and "shell" in nodes[root]["features"])
        seen = {root}
        pending = deque([(root, [name])])
        found = set()
        while pending:
            current, path = pending.popleft()
            if bevy(names[current]):
                if not client:
                    errors.append(" -> ".join(path))
                    break
                found.add(names[current])
            for dep in nodes[current]["dependencies"]:
                if dep not in seen:
                    seen.add(dep)
                    pending.append((dep, path + [names[dep]]))
        if found and client:
            inventory[name] = sorted(found)
    return inventory, sorted(errors)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--list", action="store_true", help="list resolved Bevy packages per client")
    args = parser.parse_args()
    inventory, errors = audit(json.load(sys.stdin))
    for name, packages in sorted(inventory.items()):
        print(f"{name} reaches {len(packages)} Bevy packages")
        if args.list:
            print(" ".join(packages))
    for path in errors:
        print(f"Unexpected Bevy dependency: {path}", file=sys.stderr)
    return int(bool(errors))


if __name__ == "__main__":
    sys.exit(main())
