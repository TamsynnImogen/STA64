"""Tests of tools/system_order.py on made-up listings, and of the committed rules file."""
import contextlib
import io
import re
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest.mock import patch

import system_order as s

RULES = """
[drawing]
data = ["bevy::Transform"]
[[follow]]
follower = 'map::sky'
source = 'input::camera'
[messages]
types = ["ui::Notice"]
[[state]]
systems = 'menu::.*'
states = ["FrontEnd"]
[[state]]
systems = 'match::.*'
states = ["InGame"]
[[harmless]]
a = 'ui::panel'
b = 'ui::tip'
data = ["ui::Theme"]
reason = "drawn a frame later"
[commands]
unaffected = ['bevy::.*']
systems = ['save::.*']
"""


class Names(unittest.TestCase):
    def test_the_crate_of_a_client_system_does_not_show(self):
        self.assertEqual(s.short("sta64::map::sky"), "map::sky")
        self.assertEqual(s.short("sta64_shared::sim_link::step"), "sim_link::step")
        self.assertEqual(s.short("bevy::Query<sta64_shared::clock::AnimClock, sta64::map::Sky>"), "bevy::Query<clock::AnimClock, map::Sky>")


class Compare(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)
        (self.dir / "rules.toml").write_text(RULES)

    def listing(self, name, order, pairs=(), filler=True):
        """A folder with the same listing for every launch mode; the filler is a pair the rules settle."""
        if filler:
            order, pairs = [*order, "sta64::menu::a", "sta64::match::b"], [*pairs, "sta64::menu::a | sta64::match::b | x::Any"]
        folder = self.dir / name
        folder.mkdir()
        for mode in s.MODES:
            (folder / f"{mode}_order.txt").write_text("".join(f"{n}\n" for n in order))
            (folder / f"{mode}_pairs.txt").write_text("".join(f"{p}\n" for p in pairs))
        return str(folder)

    def run_tool(self, *args):
        out = io.StringIO()
        with patch.object(s, "RULES", self.dir / "rules.toml"), contextlib.redirect_stdout(out):
            failed = s.main(list(args))
        return failed, out.getvalue()

    def test_the_same_listing_twice_passes(self):
        order, pairs = ["sta64::ui::panel", "sta64::ui::tip"], ["sta64::ui::panel | sta64::ui::tip | sta64::ui::Theme"]
        failed, out = self.run_tool(self.listing("a", order, pairs), self.listing("b", order, pairs))
        self.assertFalse(failed, out)

    def test_a_turned_pair_passes_only_with_a_rule_for_all_its_data(self):
        order = ["sta64::ui::panel", "sta64::ui::tip"]
        before = self.listing("a", order, ["sta64::ui::panel | sta64::ui::tip | sta64::ui::Theme"])
        turned = self.listing("b", order[::-1], ["sta64::ui::tip | sta64::ui::panel | sta64::ui::Theme"])
        failed, out = self.run_tool(before, turned)
        self.assertFalse(failed, out)
        self.assertIn("1 pairs changed sides, 1 settled", out)
        more = self.listing("c", order[::-1], ["sta64::ui::tip | sta64::ui::panel | sta64::ui::Clicks, sta64::ui::Theme"])
        failed, out = self.run_tool(before, more)
        self.assertTrue(failed)
        self.assertIn("ui::tip before ui::panel\n      changed sides; ui::Clicks", out)

    def test_a_new_pair_without_a_rule_fails(self):
        order = ["sta64::save::save_match", "sta64::ui::clicks"]
        new = self.listing("b", order, ["sta64::save::save_match | sta64::ui::clicks | sta64::ui::Clicks"])
        failed, out = self.run_tool(self.listing("a", order), new)
        self.assertTrue(failed)
        self.assertIn("save::save_match before ui::clicks\n      are new", out)

    def test_a_pair_that_was_there_before_without_a_rule_fails(self):
        order, pairs = ["sta64::x::a", "sta64::x::b"], ["sta64::x::a | sta64::x::b | "]
        failed, out = self.run_tool(self.listing("a", order, pairs), self.listing("b", order, pairs))
        self.assertTrue(failed)
        self.assertIn("the whole world", out)

    def test_moved_systems_need_a_rename_and_are_then_compared(self):
        before = self.listing("a", ["sta64::ui::font::draw", "sta64::ui::tip"], ["sta64::ui::font::draw | sta64::ui::tip | sta64::ui::font::Glyphs"])
        after = self.listing("b", ["sta64::ui::tip", "sta64::render::font::draw"], ["sta64::ui::tip | sta64::render::font::draw | sta64::render::font::Glyphs"])
        failed, out = self.run_tool(before, after)
        self.assertTrue(failed)
        self.assertIn("2 systems are not the same", out)
        failed, out = self.run_tool(before, after, "--rename", "ui::font=render::font")
        self.assertTrue(failed)
        self.assertIn("0 systems are not the same", out)
        self.assertIn("1 pairs changed sides, 0 settled", out)

    def test_a_rename_takes_whole_path_parts_and_must_match(self):
        rename = s.Renames(["ui::font=render::font"])
        self.assertEqual(rename("ui::font::draw"), "render::font::draw")
        self.assertEqual(rename("Pipe(ui::font::a, ui::font::b)"), "Pipe(render::font::a, render::font::b)")
        self.assertEqual(rename("ui::font_size::draw"), "ui::font_size::draw")
        self.assertEqual(rename("frontend::ui::font::draw"), "frontend::ui::font::draw")
        same = self.listing("a", ["sta64::x::a"])
        failed, out = self.run_tool(same, same, "--rename", "ui::nothing=ui::new")
        self.assertTrue(failed)
        self.assertIn("matches nothing", out)

    def test_an_added_system_must_be_named(self):
        before, after = self.listing("a", ["sta64::x::a"]), self.listing("b", ["sta64::x::a", "sta64::x::b"])
        self.assertTrue(self.run_tool(before, after)[0])
        failed, out = self.run_tool(before, after, "--expect", "x::b")
        self.assertFalse(failed, out)
        self.assertIn("--expect x::b excused:\n  x::b: 0 -> 1 times", out)
        failed, out = self.run_tool(before, after, "--expect", "x::b", "--expect", "x::c")
        self.assertTrue(failed)
        self.assertIn("--expect x::c matches nothing", out)

    def test_a_pattern_for_every_system_is_refused(self):
        same = self.listing("a", ["sta64::x::a"])
        for wide in (".*", ".+", ".*::.*", r"[\w:]+"):
            with self.assertRaises(SystemExit, msg=wide):
                self.run_tool(same, same, "--expect", wide)

    def test_half_a_rename_fails(self):
        """Two of three moved systems are renamed, the third went elsewhere."""
        before = self.listing("a", ["sta64::ui::font::draw", "sta64::ui::font::load", "sta64::ui::keys::read"])
        after = self.listing("b", ["sta64::render::font::draw", "sta64::render::font::load", "sta64::shared::keys::read"])
        failed, out = self.run_tool(before, after, "--rename", "ui::font=render::font")
        self.assertTrue(failed)
        self.assertIn("2 systems are not the same", out)
        self.assertIn("ui::keys::read: 1 -> 0", out)
        self.assertIn("shared::keys::read: 0 -> 1", out)
        self.assertFalse(self.run_tool(before, after, "--rename", "ui::font=render::font", "--rename", "ui::keys=shared::keys")[0])

    def test_a_pair_declared_the_other_way_round_is_reported(self):
        before = self.listing("a", ["sta64::x::a", "sta64::x::b"], ["sta64::x::a | sta64::x::b | sta64::x::Keys"])
        failed, out = self.run_tool(before, self.listing("b", ["sta64::x::b", "sta64::x::a"]))
        self.assertFalse(failed, out)
        self.assertIn("1 pairs have a declared order now, against the one they had", out)
        self.assertIn("x::b before x::a (front_end, skirmish, viewer): no rule", out)

    def test_a_rule_no_pair_needs_is_reported(self):
        same = self.listing("a", ["sta64::x::a"])
        failed, out = self.run_tool(same, same)
        self.assertFalse(failed)
        self.assertIn("1 rules are needed by no pair:\n  ui::panel | ui::tip", out)

    def test_states_messages_drawing_and_followers(self):
        rules = s.Rules(tomllib.loads(RULES))
        self.assertEqual(rules.settle("menu::a", "match::b", {"x::Clicks"}), "never in the same frame")
        self.assertIsNone(rules.settle("menu::a", "menu::b", {"x::Clicks"}))
        self.assertEqual(rules.settle("x::a", "x::b", {"Messages<ui::Notice>", "bevy::Transform"}), "by its data")
        self.assertIsNone(rules.settle("x::a", "x::b", {"Messages<ui::Click>"}))
        self.assertIsNone(rules.settle("map::sky", "input::camera", {"bevy::Transform"}))

    def test_a_missing_or_empty_listing_stops(self):
        good = self.listing("a", ["sta64::x::a"])
        with self.assertRaises(SystemExit):
            self.run_tool(good, str(self.dir / "none"))
        with self.assertRaises(SystemExit):
            self.run_tool(good, self.listing("empty", [], filler=False))
        with self.assertRaises(SystemExit):
            self.run_tool(good, self.listing("no_pairs", ["sta64::x::a"], filler=False))


class CommittedRules(unittest.TestCase):
    def test_every_rule_has_a_reason_and_no_rule_is_there_twice(self):
        table = tomllib.loads(s.RULES.read_text())
        s.Rules(table)
        keys = [(h.get("a"), h.get("b"), tuple(h.get("data", []))) for h in table["harmless"]]
        self.assertEqual(len(keys), len(set(keys)))
        self.assertTrue(all(len(h["reason"].split()) >= 2 for h in table["harmless"]))

    def test_the_systems_the_plain_rules_name_exist(self):
        """A plain name, without a pattern, is a function in the client's sources."""
        source = Path(__file__).parents[1] / "crates"
        functions = {f for p in source.glob("sta64*/src/**/*.rs") for f in re.findall(r"\bfn (\w+)", p.read_text(encoding="utf-8"))}
        for h in tomllib.loads(s.RULES.read_text())["harmless"]:
            for name in (h.get("a", ""), h.get("b", "")):
                if re.fullmatch(r"[\w:]+", name):
                    self.assertIn(name.split("::")[-1], functions, name)


if __name__ == "__main__":
    unittest.main()
