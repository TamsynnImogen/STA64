#!/usr/bin/env python3
"""Compare the order of the client's systems before and after a change.

    tools/system_order.py <before> <after> [--all]

Both folders are written by the listing in `crates/sta64/src/plugins_tests.rs` (docs/TESTBENCH.md, "Order of the
systems"). For every launch mode the tool finds the pairs of systems that share data without a declared order and
changed sides, sorts out those a rule settles, and prints the rest: these need a decision, either a declared order
or an entry in `tools/system_order_rules.toml`. Exit code 1 if any is left.

It also compares what is there for later systems when a match starts, loads, is saved or is left: Bevy applies queued
commands at certain points only, and these move with the declared order.
"""

import re
import sys
import tomllib
from collections import defaultdict
from pathlib import Path

MODES = ("front_end", "skirmish", "viewer")
RULES = Path(__file__).with_name("system_order_rules.toml")


def pairs(folder, mode):
    """{(first, second): shared data} of the pairs without a declared order."""
    out = {}
    for line in (folder / f"{mode}_pairs.txt").read_text().splitlines():
        first, second, data = (line.split(" | ") + [""])[:3]
        out[first, second] = frozenset(filter(None, data.split(", ")))
    return out


def order(folder, mode):
    """The systems as listed, with the number of times queued commands were applied before each."""
    applied, out = 0, {}
    for name in (folder / f"{mode}_order.txt").read_text().splitlines():
        if name.endswith("apply_deferred"):
            applied += 1
        else:
            out.setdefault(name, applied)
    return out


class Rules:
    def __init__(self, table):
        self.drawing = set(table["drawing"]["data"])
        self.follow = [(re.compile(f["follower"]), re.compile(f["source"])) for f in table["follow"]]
        self.messages = set(table["messages"]["types"])
        self.states = [(re.compile(s["systems"]), set(s["states"])) for s in table["state"]]
        self.harmless = [(re.compile(h.get("a", ".*")), re.compile(h.get("b", ".*")), set(h.get("data", [])), h["reason"])
                         for h in table["harmless"]]
        self.unaffected = re.compile("|".join(table["commands"]["unaffected"]))
        self.watched = re.compile("|".join(table["commands"]["systems"]))

    def states_of(self, system):
        return next((states for pattern, states in self.states if pattern.fullmatch(system)), None)

    def settle(self, first, second, data):
        """The rule that makes the order of the two irrelevant, or None."""
        a, b = short(first), short(second)
        one, other = self.states_of(a), self.states_of(b)
        if one and other and not one & other:
            return "never in the same frame"
        left = {short(d) for d in data}
        if not left:
            return None
        for x, y, needs, reason in self.harmless:
            if (x.fullmatch(a) and y.fullmatch(b)) or (x.fullmatch(b) and y.fullmatch(a)):
                if not needs:
                    return reason
                left -= needs
        messages = {d for d in left if d.startswith("Messages<")}
        if messages <= {f"Messages<{t}>" for t in self.messages}:
            left -= messages
        if not any(f.fullmatch(x) and s.fullmatch(y) for f, s in self.follow for x, y in ((a, b), (b, a))):
            left -= self.drawing
        return None if left else "by its data"


def short(name):
    name = name.replace("sta64::", "")
    return re.sub(r"^(?:\w+::)+(?=Messages<)", "", name) if "Messages<" in name else name


def main(args):
    show_all = "--all" in args
    args = [a for a in args if a != "--all"]
    if len(args) != 2:
        sys.exit(__doc__)
    before, after = map(Path, args)
    rules = Rules(tomllib.loads(RULES.read_text()))
    turned, settled, open_ = {}, defaultdict(int), {}
    for mode in MODES:
        old, new = pairs(before, mode), pairs(after, mode)
        for (a, b), data in new.items():
            if (b, a) in old and (a, b) not in old:
                turned.setdefault((a, b), (data, []))[1].append(mode)
        gone, come = {frozenset(p) for p in old} - {frozenset(p) for p in new}, {frozenset(p) for p in new} - {frozenset(p) for p in old}
        x, y = order(before, mode), order(after, mode)
        print(f"{mode}: {len(old)} -> {len(new)} pairs without a declared order ({len(gone)} fewer, {len(come)} new), "
              f"commands applied {max(x.values())} -> {max(y.values())} times")
        for name in sorted((set(x) ^ set(y))):
            print(f"  {'removed' if name in x else 'added'}: {short(name)}")
    for (a, b), (data, modes) in sorted(turned.items()):
        why = rules.settle(a, b, data)
        if why:
            settled[why] += 1
            if show_all:
                print(f"  {short(a)} now before {short(b)}: {why}")
        else:
            open_[a, b] = data, modes
    print(f"\n{len(turned)} pairs changed sides, {len(turned) - len(open_)} settled:")
    for why, n in sorted(settled.items(), key=lambda t: -t[1]):
        print(f"  {n:4} {why}")
    print(f"\n{len(open_)} need a decision:")
    for (a, b), (data, modes) in open_.items():
        print(f"  {short(a)} now before {short(b)}\n      {', '.join(sorted(map(short, data))) or 'the whole world'} ({', '.join(modes)})")
    print("\nQueued commands of a start, load, save or leave, seen in the same frame:")
    for mode in MODES:
        x, y = order(before, mode), order(after, mode)
        more, less = defaultdict(set), defaultdict(set)
        for p in (n for n in x if n in y and rules.watched.fullmatch(short(n))):
            old, new = ({q for q in o if o[q] > o[p] and not rules.unaffected.fullmatch(short(q))} for o in (x, y))
            for q in new - old:
                more[short(q)].add(short(p))
            for q in old - new:
                less[short(q)].add(short(p))
        print(f"  {mode}: {len(more)} systems see some of them earlier, {len(less)} later")
        for word, found in (("earlier", more), ("later", less)):
            for q, sources in sorted(found.items()):
                print(f"    {word}: {q} ({len(sources)} sources{': ' + ', '.join(sorted(sources)) if show_all or len(sources) < 4 else ''})")
    return bool(open_)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
