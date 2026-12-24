"""Tests of tools/profile_guard.py."""
import contextlib
import io
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import profile_guard as g

GAMES = ("Native", "Fo4", "Fo3", "Sta2Classic", "Sta1Classic", "FleetOps4")
ENUMS = (frozenset(GAMES), frozenset(("Lcars", "Armada1", "Armada2", "FleetOps")))
PROFILE = "pub enum Profile {\n    /// The default, not Fo9.\n    #[default]\n" + "".join(f"    {v},\n" for v in GAMES) + "}\n"
FULL = """match p {
    Profile::Native | Profile::Fo4 => 1,
    Profile::Fo3 | Profile::Sta2Classic => { 2 }
    Profile::Sta1Classic => 3,
    Profile::FleetOps4 => 4,
}"""


class Lines(unittest.TestCase):
    def count(self, code: str, expected: int):
        self.assertEqual(len(g.hits(code, ENUMS)), expected, code)

    def test_names_and_family_functions_count_once_per_line(self):
        self.count("if p == Profile::Fo4 || p == sta_content::Profile::Fo3 {}", 1)
        self.count("a(p.is_armada2());\nb(p.has_fo_hook());\nlist.filter(Profile::is_armada2)", 3)
        self.count("if ui == UiProfile::Armada2 {}", 1)
        self.count("Profile::detect(vfs); Profile::ALL; Model::Native; db.profile()", 0)

    def test_a_condition_over_several_lines_is_one(self):
        self.count("matches!(\n    p,\n    Profile::Fo3\n        | Profile::Fo4\n        | Profile::FleetOps4\n)", 1)
        self.count("p == Profile::Fo3\n    || p == Profile::Fo4", 1)

    def test_comments_and_strings_do_not_count(self):
        self.count('// Profile::Fo4\n/* Profile::Fo4\n */\nlet s = "Profile::Fo4 \\" Profile::Fo3";\nlet r = r#"Profile::Fo4"#;', 0)
        self.count("let quote = '\"'; if p == Profile::Fo4 {} let q = '\"';", 1)

    def test_imports_and_aliases(self):
        self.count("use sta_content::{Db, Profile as P};\nfn f() { p == P::Fo4 }", 1)
        self.count("use crate::Profile::{self as Q, Fo4 as Roots};\nfn f() { p == Roots }\nfn h() { p == Q::Fo3 }", 2)
        self.count("fn f() {\n    use Profile::*;\n    p == Fo4\n}\nfn h() { m == Native }", 1)
        self.count("use Profile::Fo4;\nfn f() { other::Fo4; x.Fo4; S { Fo4: 1 } }", 0)

    def test_self_counts_only_inside_the_enum(self):
        self.count("impl Profile {\n fn a(self) { self == Self::Fo4 }\n}\nimpl Model {\n fn b(self) { self == Self::Fo4 }\n}", 1)

    def test_a_match_over_every_game_is_free(self):
        self.count(FULL, 0)
        self.count(FULL.replace("=> 1", "=> f(p.is_armada2())"), 1)
        self.count("use Profile::*;\nfn f() { match p { Native | Fo4 | Fo3 => 1, Sta2Classic | Sta1Classic => 2, FleetOps4 => 3 } }", 0)
        self.count(FULL.replace("match p", "match (p, on)").replace("Profile::Native | Profile::Fo4", "(Profile::Native | Profile::Fo4, _)")
                   .replace("Profile::Fo3 | Profile::Sta2Classic", "(Profile::Fo3 | Profile::Sta2Classic, _)")
                   .replace("Profile::Sta1Classic =>", "(Profile::Sta1Classic, true) => 0,\n (Profile::Sta1Classic, _) =>")
                   .replace("Profile::FleetOps4 =>", "(Profile::FleetOps4, _) =>"), 0)

    def test_a_match_with_a_catch_all_or_a_guard_counts(self):
        self.count("match p {\n    Profile::Fo4 => 1,\n    _ => 2,\n}", 1)
        self.count(FULL.replace("    Profile::FleetOps4 =>", "    _ =>"), 3)
        self.count(FULL.replace("    Profile::FleetOps4 =>", "    other =>"), 3)
        self.count(FULL.replace("Profile::FleetOps4 =>", "Profile::FleetOps4 if on =>"), 4)
        self.count("match (p, on) {\n    (Profile::Fo4, true) => 1,\n    (_, _) => 2,\n}", 1)
        self.count(FULL.replace("match p {", "match p {\n    x if x.has_fo_hook() => 0,"), 1)

    def test_test_items_are_free(self):
        self.count("#[cfg(test)]\nmod tests {\n    fn f() { Profile::Fo4 }\n}\nfn g() { Profile::Fo3 }", 1)
        self.count("#[cfg(all(test, unix))]\n#[allow(dead_code)]\nfn f(a: [u8; 2]) { Profile::Fo4 }", 0)
        self.count("#![cfg(test)]\nfn f() { Profile::Fo4 }", 0)
        self.count('#[cfg(not(test))]\nfn f() { Profile::Fo4 }\n#[cfg(any(test, unix))]\nfn g() { Profile::Fo4 }', 2)

    def test_the_allow_comment_needs_a_reason(self):
        for code, why in (
                ("a(Profile::Fo4); // profile-guard: allow, restores old snapshots", "restores old snapshots"),
                ("// profile-guard: allow, restores old snapshots\n// of that game\na(Profile::Fo4);", "restores old snapshots"),
                ("b(); // profile-guard: allow, restores old snapshots\na(Profile::Fo4);", None),
                ("a(Profile::Fo4); // profile-guard: allow", None)):
            self.assertEqual([h.allowed for h in g.hits(code, ENUMS)], [why], code)


class Check(unittest.TestCase):
    """`check` in a small repository, against its first commit."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        p = patch.object(g, "ROOT", self.root)
        p.start()
        self.addCleanup(p.stop)
        self.git("init", "-q")
        self.write("sta_content/src/features.rs", PROFILE)
        self.write("sta_sim/src/lib.rs", "mod a;\n#[cfg(test)]\nmod support;\n")
        self.write("sta_sim/src/a.rs", "fn a() { p == Profile::Fo4 }\nfn b() { p.is_armada2() }\n")
        self.write("sta64/src/lib.rs", "fn c() { p == Profile::Fo3 }\n")
        self.git("add", ".")
        self.git("-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false",
                 "commit", "-q", "--no-verify", "-m", "base")

    def git(self, *args):
        subprocess.run(["git", *args], cwd=self.root, check=True)

    def write(self, path, text):
        path = self.root / "crates" / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def check(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out), patch.dict(g.os.environ, {"GITHUB_ACTIONS": ""}):
            code = g.check("HEAD")
        return code, out.getvalue()

    def test_nothing_new_passes(self):
        self.assertEqual(self.check()[0], 0)

    def test_a_new_test_fails_with_its_file_and_line_in_every_crate(self):
        self.write("sta_sim/src/a.rs", "fn n() { p != Profile::Fo3 }\nfn a() { p == Profile::Fo4 }\nfn b() { p.is_armada2() }\n")
        self.write("sta64/src/new.rs", "\nfn d() { p.has_fo_hook() }\n")
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn("crates/sta_sim/src/a.rs:1: ", out)
        self.assertNotIn("a.rs:2: ", out)
        self.assertIn("crates/sta64/src/new.rs:2: ", out)
        self.assertIn("rules.rs", out)

    def test_free_places(self):
        line = "fn n() { p == Profile::Fo3 }\n"
        for path in ("sta_sim/src/repair/rules.rs", "sta_content/src/unit.rs", "sta_content/src/weapon/parse.rs",
                     "sta_sim/src/support.rs", "sta_sim/src/support/more.rs", "sta_sim/src/a_tests.rs",
                     "sta_sim/src/fake.rs", "sta_testkit/src/lib.rs", "sta_sim/tests/run.rs"):
            self.write(path, line)
        self.assertEqual(self.check()[0], 0)
        self.write("sta_content/src/launch.rs", line)
        self.assertEqual(self.check()[0], 1)

    def test_moved_code_is_not_new(self):
        self.write("sta_sim/src/a.rs", "fn b() { p.is_armada2() }\n")
        self.write("sta_sim/src/deep/b.rs", "    pub(crate) fn a() { p == sta_content::Profile::Fo4 }\n")
        self.assertEqual(self.check()[0], 0)

    def test_code_moved_to_another_crate_is_booked_over(self):
        self.write("sta64/src/lib.rs", "")
        self.write("sta64_core/src/lib.rs", "pub fn c() { p == crate::Profile::Fo3 }\n")
        self.assertEqual(self.check()[0], 0)
        self.write("sta64/src/lib.rs", "fn new() { p == Profile::Sta1Classic }\n")
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn("sta64: 1 lines", out)

    def test_a_file_renamed_into_another_crate_keeps_its_count(self):
        body = "".join(f"fn keep_{i}() {{}}\n" for i in range(20))
        self.write("sta64/src/lib.rs", body + "fn c() { p == Profile::Fo3 }\n")
        self.git("add", ".")
        self.git("-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false",
                 "commit", "-q", "--no-verify", "-m", "more")
        self.write("sta64_core/src/lib.rs", body + "fn c(q: P) { q == Profile::Fo3 }\n")
        (self.root / "crates/sta64/src/lib.rs").unlink()
        self.git("add", ".")
        self.assertEqual(self.check()[0], 0)

    def test_an_allowed_test_passes_and_is_listed(self):
        self.write("sta64/src/new.rs", "// profile-guard: allow, restores old snapshots\nfn d() { p.has_fo_hook() }\n")
        code, out = self.check()
        self.assertEqual(code, 0)
        self.assertIn("crates/sta64/src/new.rs:2: allowed: restores old snapshots", out)


class Repository(unittest.TestCase):
    def test_the_loaders_exist_and_the_enums_are_found(self):
        content = g.ROOT / "crates/sta_content/src"
        self.assertEqual([m for m in sorted(g.LOADERS) if not (content / f"{m}.rs").is_file()], [])
        tree = g.Tree()
        self.assertIn("Native", tree.variants("Profile"))
        self.assertIn("Lcars", tree.variants("UiProfile"))
        for family in g.FAMILIES:
            self.assertTrue(any(f"fn {family}(self) -> bool" in t for t in tree.files.values()), family)


if __name__ == "__main__":
    unittest.main()
