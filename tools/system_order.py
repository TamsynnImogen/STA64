#!/usr/bin/env python3
"""Compare the order of the client's systems before and after a change.

    tools/system_order.py <before> <after> [--rename OLD=NEW]... [--expect NAME]... [--all]

Both folders are written by the listing in `crates/sta64/src/plugins_tests.rs` (docs/TESTBENCH.md, "Order of the
systems"). For every launch mode the tool takes the pairs of systems that share data without a declared order and looks
for the rule in `tools/system_order_rules.toml` that says why their order does not matter. It fails (exit code 1) on:

- a pair without a rule, whether it changed sides, is new, or was there before;
- a system that only one of the two listings has. A moved one is matched with `--rename`, one that was really added or
  removed is named with `--expect` (a regular expression for the whole name; what it excused is listed).

`--rename` replaces the start of a path in the listing before, for systems and data: `--rename ui::sprite_font=render::sprite_font`.
Names are without the crate of the client they are in (`sta64::`, `sta64_shared::`, …).

It only reports the pairs that got a declared order against the one they had, the rules no pair needs, and what is
there for later systems when a match starts, loads, is saved or is left: Bevy applies queued commands at certain
points only, and these move with the declared order.
"""

import argparse
import re
import sys
import tomllib
from collections import Counter, defaultdict
from pathlib import Path

MODES = ("front_end", "skirmish", "viewer")
# A system that does not exist: a pattern that takes it takes anything.
NOWHERE = "no_such_module::no_such_system"
RULES = Path(__file__).with_name("system_order_rules.toml")


def short(name):
    name = re.sub(r"\bsta64(_[a-z]+)?::", "", name)
    return re.sub(r"^(?:\w+::)+(?=Messages<)", "", name) if "Messages<" in name else name


class Renames:
    """Old module paths to new ones, on whole path parts only."""

    def __init__(self, pairs):
        self.pairs = []
        for pair in pairs:
            old, sep, new = pair.partition("=")
            if not (old and sep and new):
                sys.exit(f"--rename needs OLD=NEW, not '{pair}'")
            self.pairs.append((re.compile(rf"(?<![\w:]){re.escape(short(old))}(?!\w)"), short(new), pair))
        self.used = set()

    def __call__(self, name):
        for pattern, new, pair in self.pairs:
            changed = pattern.sub(new, name)
            if changed != name:
                self.used.add(pair)
                return changed
        return name


class Listing:
    """One folder: the pairs and the order of the systems of a launch mode, with short names."""

    def __init__(self, folder, rename=lambda name: name):
        self.folder, self.name = folder, lambda n: rename(short(n))

    def lines(self, mode, kind):
        path = self.folder / f"{mode}_{kind}.txt"
        try:
            text = path.read_text().splitlines()
        except OSError as error:
            sys.exit(f"cannot read the listing: {error}")
        if not text:
            sys.exit(f"{path} is empty")
        return text

    def pairs(self, mode):
        """{(first, second): shared data} of the pairs without a declared order."""
        out = {}
        for line in self.lines(mode, "pairs"):
            first, second, data = (line.split(" | ") + [""])[:3]
            out[self.name(first), self.name(second)] = frozenset(self.name(d) for d in data.split(", ") if d)
        return out

    def order(self, mode):
        """The systems as listed: (how often each is there, how often queued commands were applied before it, its place)."""
        applied, count, before, place = 0, Counter(), {}, {}
        for i, line in enumerate(self.lines(mode, "order")):
            if line.endswith("apply_deferred"):
                applied += 1
                continue
            name = self.name(line)
            count[name] += 1
            before.setdefault(name, applied)
            place.setdefault(name, i)
        return count, before, place, applied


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
        self.used = set()

    def states_of(self, system):
        return next((states for pattern, states in self.states if pattern.fullmatch(system)), None)

    def settle(self, a, b, data):
        """The rule that makes the order of the two irrelevant, or None."""
        one, other = self.states_of(a), self.states_of(b)
        if one and other and not one & other:
            return "never in the same frame"
        left = set(data)
        if not left:
            return None
        why = None
        for i, (x, y, needs, reason) in enumerate(self.harmless):
            if (x.fullmatch(a) and y.fullmatch(b)) or (x.fullmatch(b) and y.fullmatch(a)):
                if not needs or left & needs:
                    self.used.add(i)
                    why = why or reason
                    left -= needs or left
        messages = {d for d in left if d.startswith("Messages<")}
        if messages <= {f"Messages<{t}>" for t in self.messages}:
            left -= messages
        if not any(f.fullmatch(x) and s.fullmatch(y) for f, s in self.follow for x, y in ((a, b), (b, a))):
            left -= self.drawing
        return None if left else why or "by its data"

    def unused(self):
        for i, (a, b, data, reason) in enumerate(self.harmless):
            if i not in self.used:
                yield f"{a.pattern} | {b.pattern}: {reason}"


def compare(before, after, rules, expect=(), show_all=False, out=print):
    """Prints the comparison; True if something needs a decision."""
    expect = {e: re.compile(e) for e in expect}
    excused = defaultdict(set)
    unmatched, turned, new, standing, against = defaultdict(set), {}, {}, {}, {}
    for mode in MODES:
        old_pairs, pairs = before.pairs(mode), after.pairs(mode)
        old_count, _, old_place, old_applied = before.order(mode)
        count, _, place, applied = after.order(mode)
        for name in set(old_count) | set(count):
            if old_count[name] != count[name]:
                by = [e for e, pattern in expect.items() if pattern.fullmatch(name)]
                for e in by:
                    excused[e].add((name, old_count[name], count[name]))
                if not by:
                    unmatched[name, old_count[name], count[name]].add(mode)
        per_mode = 0
        for (a, b), data in pairs.items():
            if (a, b) in old_pairs:
                kind = standing
            elif (b, a) in old_pairs:
                kind, per_mode = turned, per_mode + 1
            else:
                kind = new
            known, modes = kind.setdefault((a, b), (set(), []))
            known |= data
            modes.append(mode)
        for (a, b), data in old_pairs.items():
            # Undeclared before, declared now: the pair is gone from the list. A system listed twice has no one place.
            if (a, b) not in pairs and (b, a) not in pairs and old_count[a] == old_count[b] == count[a] == count[b] == 1 and place[b] < place[a]:
                known, modes = against.setdefault((b, a), (set(), []))
                known |= data
                modes.append(mode)
        out(f"{mode}: {len(old_pairs)} -> {len(pairs)} pairs without a declared order, {per_mode} of them changed sides, "
            f"commands applied {old_applied} -> {applied} times")

    open_, settled = {}, {}
    for title, kind in (("changed sides", turned), ("are new", new), ("stand as before", standing)):
        why = {pair: rules.settle(*pair, data) for pair, (data, _) in kind.items()}
        settled[title] = Counter(w for w in why.values() if w)
        open_[title] = [(pair, *kind[pair]) for pair in sorted(kind) if not why[pair]]
        out(f"\n{len(kind)} pairs {title}, {len(kind) - len(open_[title])} settled by a rule{'' if kind is standing else ':'}")
        if kind is standing:
            continue
        if show_all:
            for (a, b) in sorted(kind):
                if why[a, b]:
                    out(f"  {a} before {b}: {why[a, b]}")
        else:
            for reason, n in settled[title].most_common():
                out(f"  {n:4} {reason}")
    out(f"\n{len(against)} pairs have a declared order now, against the one they had:")
    for (a, b), (data, modes) in sorted(against.items()):
        why = rules.settle(a, b, data) or f"no rule, it matters: {', '.join(sorted(data))}"
        out(f"  {a} before {b} ({', '.join(modes)}): {why}")

    left = [(title, *item) for title, items in open_.items() for item in items]
    out(f"\n{len(left)} pairs without a rule need a decision:")
    for title, (a, b), data, modes in left:
        out(f"  {a} before {b}\n      {title}; {', '.join(sorted(data)) or 'the whole world'} ({', '.join(modes)})")
    out(f"\n{len(unmatched)} systems are not the same in both listings (--rename or --expect):")
    for (name, was, now), modes in sorted(unmatched.items()):
        out(f"  {name}: {was} -> {now} times ({', '.join(m for m in MODES if m in modes)})")
    for e in expect:
        out(f"\n--expect {e} {'excused:' if excused[e] else 'matches nothing'}")
        for name, was, now in sorted(excused[e]):
            out(f"  {name}: {was} -> {now} times")
    unused = list(rules.unused())
    out(f"\n{len(unused)} rules are needed by no pair:")
    for line in unused:
        out(f"  {line}")
    commands(before, after, rules, show_all, out)
    return bool(left or unmatched or any(not excused[e] for e in expect))


def commands(before, after, rules, show_all, out):
    out("\nQueued commands of a start, load, save or leave, seen in the same frame:")
    for mode in MODES:
        x, y = before.order(mode)[1], after.order(mode)[1]
        more, less = defaultdict(set), defaultdict(set)
        for p in (n for n in x if n in y and rules.watched.fullmatch(n)):
            old, new = ({q for q in o if o[q] > o[p] and not rules.unaffected.fullmatch(q)} for o in (x, y))
            for q in (new - old) & set(x):
                more[q].add(p)
            for q in (old - new) & set(y):
                less[q].add(p)
        out(f"  {mode}: {len(more)} systems see some of them earlier, {len(less)} later")
        for word, found in (("earlier", more), ("later", less)):
            for q, sources in sorted(found.items()):
                named = ": " + ", ".join(sorted(sources)) if show_all or len(sources) < 4 else ""
                out(f"    {word}: {q} ({len(sources)} sources{named})")


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--rename", action="append", default=[], metavar="OLD=NEW")
    parser.add_argument("--expect", action="append", default=[], metavar="NAME")
    parser.add_argument("--all", action="store_true", help="also print every settled pair")
    args = parser.parse_args(argv)
    for e in args.expect:
        if re.fullmatch(e, NOWHERE):
            sys.exit(f"--expect {e} would excuse any system: name the ones you mean")
    renames = Renames(args.rename)
    rules = Rules(tomllib.loads(RULES.read_text()))
    failed = compare(Listing(args.before, renames), Listing(args.after), rules, args.expect, args.all)
    for pair in args.rename:
        if pair not in renames.used:
            print(f"\n--rename {pair} matches nothing")
            failed = True
    return failed


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
