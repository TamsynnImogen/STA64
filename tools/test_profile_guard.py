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
        self.assertEqual(len(g.scan(code, ENUMS)[0]), expected, code)

    def test_names_and_family_functions_count_once_per_line(self):
        self.count("if p == Profile::Fo4 || p == sta_content::Profile::Fo3 {}", 1)
        self.count("a(p.is_armada2());\nb(p.has_fo_hook());\nlist.filter(Profile::is_armada2)", 3)
        self.count("if p.is_armada2() && p != Profile::Fo4 {}", 1)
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

    def test_generic_test_items_are_free_to_their_end(self):
        for item in ("fn t<A, B>(a: A, b: B) { Profile::Fo4 }", "fn t<A>(a: A) where A: X, Vec<A>: Y<A, u8> { Profile::Fo4 }",
                     "impl<A, B> T<A, B> for S { fn f() { Profile::Fo4 } }", "static M: Map<A, B> = Map { p: Profile::Fo4 };",
                     "pub(crate) const M: [(A, B); 2] = f(Profile::Fo4);", "let m: Map<A, B> = f(S { a: 1 }, Profile::Fo4);",
                     "struct S<A, B>(A, B) where A: X, B: Y<{ Profile::Fo4 }>;"):
            self.count(f"#[cfg(test)]\n{item}\nfn after() {{ Profile::Fo3 }}", 1)

    def test_fields_variants_and_arms_for_tests_end_at_their_comma(self):
        self.count("S {\n #[cfg(test)]\n a: f(Profile::Fo4, 1),\n b: Profile::Fo3,\n}", 1)
        self.count("impl Profile {\n fn f() { S {\n #[cfg(test)]\n union: 1\n }; }\n fn g() { Self::Fo3 }\n}", 1)
        self.count("enum E {\n #[cfg(test)]\n A { x: Map<A, B> },\n #[cfg(test)]\n B(u8, u8),\n}\nfn f() { Profile::Fo3 }", 1)
        self.count("match x {\n #[cfg(test)]\n S { a, .. } => Profile::Fo4,\n #[cfg(test)]\n B => { Profile::Fo4 }\n _ => Profile::Fo3,\n}", 1)

    def test_line_breaks_play_no_part(self):
        for code, n in (
                ("if a.is_armada2() && x && p != Profile::Fo4 { f() }", 1),
                ("for p in [Profile::Fo3, Profile::Fo4, Profile::FleetOps4] { f() }", 1),
                ("f(a.has_fo_hook(), Profile::Fo3, g(Profile::Fo4));", 1),
                ("let a = p == Profile::Fo3; let b = p == Profile::Fo4;", 2),
                ("S { a: p == Profile::Fo3, b: p == Profile::Fo4 }", 2),
                ("if p == Profile::Fo3 { 1 } else if p == Profile::Fo4 { 2 }", 2)):
            self.count(code, n)
            self.count(code.replace(" ", "\n    "), n)
        for bare, braced in (("match x { A => p == Profile::Fo3, _ => 1 }", "match x { A => { p == Profile::Fo3 } _ => 1 }"),
                             ("match p { Profile::Fo4 => p.is_armada2(), _ => 1 }", "match p { Profile::Fo4 => { p.is_armada2() } _ => 1 }"),
                             ("f(p == Profile::Fo3, |a, b| a == Profile::Fo4)", "f(p == Profile::Fo3, |a, b| { a == Profile::Fo4 })")):
            self.count(bare, 1)
            self.count(braced, 1)
        self.assertEqual(g.key("f(\n    a,\n    b,\n);"), g.key("f(a, b);"))

    def test_closure_parameters_and_generics_do_not_end_an_arm(self):
        self.count(FULL.replace("=> 1", "=> |a, b| a"), 0)
        self.count(FULL.replace("=> 1", "=> move |a: u8, _| f(a)"), 0)
        self.count(FULL.replace("=> 1", "=> Map::<A, B>::new()"), 0)

    def allowed(self, code: str, *why):
        """Each counted statement has this reason (None: not allowed); returns what is wrong with the comments."""
        hits, faults = g.scan(code, ENUMS)
        self.assertEqual([h.allowed for h in hits], list(why), code)
        return [h.allowed for h in faults]

    def test_the_allow_comment(self):
        ok, why = "// profile-guard: allow, restores old snapshots", "restores old snapshots"
        for code in (f"a(Profile::Fo4); {ok}", f"{ok}\na(Profile::Fo4);",
                     f"let x = a\n    .b()\n    .c(Profile::Fo4); {ok}",
                     f"{ok}\nlet x = a\n    .b()\n    .c(Profile::Fo4);",
                     f"{ok}\n#[allow(dead_code)]\nlet x = Profile::Fo4;",
                     f"#[allow(dead_code)]\n{ok}\nlet x = Profile::Fo4;",
                     f"{ok}\nif a\n    && p == Profile::Fo4\n{{ f() }}",
                     f"{ok}\nlet x = a.filter(|q| {{\n    let y = 1;\n    q == Profile::Fo4\n}});",
                     f"{ok}\nfor x in y.map(|q| {{\n    b();\n    q == Profile::Fo4\n}}) {{\n    c();\n}}",
                     f"{ok}\nlet x = match y {{\n    A if z => S {{ b: p == Profile::Fo4 }},\n    _ => T,\n}};",
                     f"{ok}\nlet x = S {{\n    a: 1,\n    b: p == Profile::Fo4,\n}};",
                     f"{ok}\nlet x = match p {{\n    Profile::Fo4 => 1,\n    _ => 2,\n}};"):
            self.assertEqual(self.allowed(code, why), [], code)
        self.assertEqual(self.allowed(f"{ok}\n// of that game\na(Profile::Fo4);", why + " of that game"), [])
        self.assertEqual(self.allowed("// profile-guard: allow, old\n// snapshots\na(Profile::Fo4);", "old snapshots"), [])

    def test_the_allow_comment_does_not_reach_into_bodies_or_the_next_statement(self):
        ok = "// profile-guard: allow, restores old snapshots"
        for code in (f"b(); {ok}\na(Profile::Fo4);", f"{ok}\nfn f() {{\n    a(Profile::Fo4);\n}}",
                     f"{ok}\nlet Some(x) = y else {{\n    b();\n    a(Profile::Fo4);\n}};",
                     f"{ok}\nlet x = if y {{\n    a(Profile::Fo4)\n}} else {{ 1 }};",
                     f"{ok}\nlet x = y.map(|q| {{\n    if q {{\n        a(Profile::Fo4);\n    }}\n}});",
                     f"{ok}\nlet x = y.map(|q| {{\n    b();\n    if q {{\n        a(Profile::Fo4);\n    }}\n}});",
                     f"{ok}\nfor x in y.map(|q| {{\n    b();\n    q\n}}) {{\n    a(Profile::Fo4);\n}}",
                     f"{ok}\nif x {{\n    a(Profile::Fo4);\n}}", f"{ok}\nb();\na(Profile::Fo4);",
                     f"{ok}\nmatch x {{\n    A => {{\n        b();\n        a(Profile::Fo4);\n    }}\n}}"):
            self.assertEqual(self.allowed(code, None), ["no counted statement on this line or directly below"], code)

    def test_a_malformed_allow_comment_is_reported_with_the_form(self):
        for comment in ("// profile-guard: allow", "// profile-guard: allow: restores old snapshots",
                        "// profile-guard: allow, old", "// profile-guard restores old snapshots",
                        "/* profile-guard: ignore, restores old snapshots */"):
            wrong = self.allowed(f"{comment}\na(Profile::Fo4);", None)
            self.assertEqual(wrong, [f"write it as `{g.FORM}`"], comment)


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
        self.commit()

    def commit(self):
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

    def test_a_reformatted_or_edited_statement(self):
        self.write("sta_sim/src/a.rs", "fn a() {\n    p\n        == Profile::Fo4\n}\nfn b() { p.is_armada2() }\n")
        self.assertEqual(self.check()[0], 0)
        self.write("sta_sim/src/a.rs", "fn a() { p == Profile::Fo3 }\nfn b() { p.is_armada2() }\nfn c() { p.is_armada2() }\n")
        self.assertIn("a.rs:1: new or changed test", self.check()[1])

    def test_a_comment_that_does_nothing_is_a_warning(self):
        self.write("sta_sim/src/a.rs", "// profile-guard: allow: old snapshots\nfn a() { p == Profile::Fo4 }\nfn b() { p.is_armada2() }\n")
        code, out = self.check()
        self.assertEqual(code, 0)
        self.assertIn("a.rs:1: this comment allows nothing: write it as `// profile-guard: allow, ", out)

    def test_loaders_may_become_folders_or_be_renamed(self):
        body = "".join(f"fn keep_{i}() {{ p == Profile::Fo3; }}\n" for i in range(9))
        self.write("sta_content/src/planet.rs", body)
        self.write("sta_content/src/weapon.rs", body.replace("keep", "arm"))
        self.commit()
        content = self.root / "crates/sta_content/src"
        (content / "planet").mkdir()
        (content / "planet.rs").rename(content / "planet/mod.rs")
        (content / "weapon.rs").rename(content / "guns.rs")
        self.git("add", "-A")
        self.assertEqual(self.check()[0], 0)
        self.write("sta_content/src/launch.rs", body)
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn("LOADERS", out)

    def test_only_the_enum_of_sta_content_is_the_game_profile(self):
        self.write("a2fmt/src/lib.rs", "pub enum Profile {\n    Fast,\n}\nfn f() { Profile::Fast }\n")
        self.assertEqual(self.check()[0], 0)
        self.write("sta64/src/lib.rs", "fn c() { p == Profile::Fo3 }\nfn d() { p == Profile::Fo4 }\n")
        self.assertEqual(self.check()[0], 1)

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

    def test_the_client_crates_count_as_one(self):
        self.write("sta64/src/lib.rs", "")
        self.write("sta64_ui/src/lib.rs", "pub fn renamed(q: P) { q == crate::Profile::Fo3 }\n")
        self.assertEqual(self.check()[0], 0)
        self.write("sta64/src/lib.rs", "fn new() { p == Profile::Sta1Classic }\n")
        self.assertEqual(self.check()[0], 1)

    def test_a_line_moved_to_another_crate_is_booked_over(self):
        self.write("sta64/src/lib.rs", "")
        self.write("sta_ai/src/lib.rs", "pub fn c() { p == sta_content::Profile::Fo3 }\n")
        self.assertEqual(self.check()[0], 0)
        self.write("sta64/src/lib.rs", "fn new() { p == Profile::Sta1Classic }\n")
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn("sta64: 1 tests", out)

    def test_an_allowed_test_passes_and_is_listed(self):
        self.write("sta64/src/new.rs", "// profile-guard: allow, restores old snapshots\nfn d() { p.has_fo_hook() }\n")
        code, out = self.check()
        self.assertEqual(code, 0)
        self.assertIn("crates/sta64/src/new.rs:2: allowed: restores old snapshots", out)


class Repository(unittest.TestCase):
    def test_the_loaders_the_enums_and_the_family_functions_are_found(self):
        content = g.ROOT / "crates/sta_content/src"
        gone = [m for m in sorted(g.LOADERS) if not ((content / f"{m}.rs").is_file() or (content / m).is_dir())]
        self.assertEqual(gone, [], "renamed or removed loaders: update LOADERS in tools/profile_guard.py")
        tree = g.Tree()
        self.assertIn("Native", tree.variants("Profile", "sta_content"))
        self.assertIn("Lcars", tree.variants("UiProfile", "sta64"))
        for family in g.FAMILIES:
            self.assertTrue(any(f"fn {family}(self) -> bool" in t for t in tree.files.values()), family)


if __name__ == "__main__":
    unittest.main()
