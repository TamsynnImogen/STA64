# Install-gated tests

Some tests read a game the repository cannot ship (ADR 0003). They are ordinary tests that **skip** when the
install they need is not there, and CI never has one, so they run only on a machine that has the games. Run them
before a release; they rot otherwise (issue #1352).

## One variable per kind of install

A test names the kind of install it needs (`sta_testkit::Kind`, a dev-only crate: never a dependency of a
non-test target). Each kind has its own variable; a test whose variable is unset, or whose install is of another
game, prints one line and passes:

```
SKIP: set STA64_TEST_ROOTS_INSTALL (needs a mod-family (Roots) install)
```

| Kind | Variable | Also |
| --- | --- | --- |
| First game (Armada I) | `STA64_TEST_A1_INSTALL` | `STA64_TEST_A1_PLAYTHROUGH_PLANS` optionally points to the private plans |
| Stock second game (Armada II, no mods) | `STA64_TEST_A2_STOCK_INSTALL` | |
| Mod family (Roots lineage) | `STA64_TEST_ROOTS_INSTALL` | `STA64_TEST_ROOTS_MOD` names the mod to activate |
| Fleet Operations 3.2.7 | `STA64_TEST_FO327_INSTALL` | |
| Dominion War | `STA64_TEST_DW_INSTALL` | |
| Evolution | `STA64_TEST_EVOLUTION_INSTALL` | |
| Any game, structure only | the first of the above that is set | |

`STA64_TEST_MAP` names a map the install has; without it, or when the install lacks it, a test that needs a
map takes one the install has (`sta_testkit::a_map`) and skips when it has none. `STA64_GPU_TESTS=1` is the
separate opt-in of the GPU tests, one switch for all of them; they stay off unless asked. A test that needs no
graphics card runs whenever its install is there.

A test made for one game names that kind, not "any game". A test for any game takes what differs between them from the
install (the HUD profile, a model of a class, a map with two starts) and skips with its reason when the install has none.

The client's tests (`sta64`) take these variables only, and fail when an old general one is set, so that a skip
is not taken for a pass. The tests of other crates that have not moved to `sta_testkit`
still read the old general variables `STA64_TEST_INSTALL` and `STA64_TEST_MOD` themselves, and many of them return
without a word when they are unset. So the runner sets both to the group's install too when it runs the light crates, and with them
`STA64_TEST_BMP_DIRS` (the install) and `STA64_TEST_BZN_DIRS` (its map folders, with the mod's) for the tests that read every picture or map. A test
that only fits one game must not read them: it names its kind through `sta_testkit`.

## Running the whole set before a release

```sh
cp tools/gated.example tools/gated.local     # once; git-ignored; fill in the folders of this machine
tools/run-gated --list                       # which groups have a path set, and whether the folder exists
tools/run-gated                              # every group with a path set, the light crates only
tools/run-gated --client --group mod-family  # the client's gated tests instead, one group
tools/run-gated --client --gpu               # the client's, with the GPU opt-in
```

By default the runner leaves the client (`sta64`) out: its tests need a heavy build and plenty of free memory,
which can bring a busy machine down. `--client` runs it instead of the light crates, one group at a time (use `--group`), so a full check is two runs; the runner says
so before it starts. It never launches a game either way.

`tools/run-gated` runs `tools/agent-cargo test` (or the cargo wrapper `STA64_AGENT_CARGO` names) once per
group, with only that group's variables set
(cargo's `--config env.NAME=...` form), filtered to the tests whose name contains `install` or that ask for an install under another name
(`tools/gated_tests.py --files` lists those), and prints per group
how many tests passed, failed and were skipped (a test that fails counts as one that ran), then each skipped test with its reason. After several groups it runs the
tests that ran in none of them once more with every install set (some compare games), then lists those that still did
not run: such a test checks nothing, so give it an install it can run on. The tests write only to temporary folders and never launch a game;
the installs are read only. `tools/gated.local` holds paths of your machine and is never committed. Before each group
the runner unsets every exported `STA64_TEST_*` and `STA64_GPU_*` variable and gives the group's own in cargo's
forced `env` form, so only that group's variables are in effect (`--dry-run` shows it). A value in the local file
must not contain a double quote or a backslash; the runner says which line if it does. The build goes into the folder
`CARGO_TARGET_DIR` names, else into this worktree's `target/`. Without the client it takes the wrapper's light slot.
`tools/run-gated-selftest.sh` checks the runner without building anything.

An `#[ignore]`d gated test is never run by the runner. A successful test with a
`SKIP:` line in its captured output counts once as skipped. Cargo errors fail the group even if other test targets passed.

A test that needs an install writes `SKIP: ...` and returns when it cannot run, never `unwrap`s a missing mod or
file, and has `install` in its name so the runner finds it.

For Armada I and II, the converted-campaign checks use the Rust converter and report a skip
when their respective mount is missing. The authored mission-runtime tests for AI team strength
and terminating actions also use the Lua emitted by the Rust converter.

## Armada I full-match plans

The Armada I campaign regression discovers its mission maps by position in the first story campaign.
The full-match tests use three plans in the private research workspace. Name them `first-story-win.lua`,
`first-story-loss.lua` and `second-story-win.lua`, and point `STA64_TEST_A1_PLAYTHROUGH_PLANS` at that directory.
For the second mission, the plan records moving enemy units via `note("acted " .. id)`. The test gets the
reinforcement roster from spawn events. Plans and logs can contain installation-specific data. Keep them
outside the source tree and release archives.

```sh
tools/agent-cargo test -p sta_mission --test playthrough_installed
```

Set the variables in the table for a direct run, or put them in the local config and use `tools/run-gated --group
first-game`. The full-match tests report a skip when the private plan directory is unset. The mounted technology
tree test only needs the Armada I install.
