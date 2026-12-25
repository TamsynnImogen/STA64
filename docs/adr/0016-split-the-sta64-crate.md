# ADR 0016: Split the sta64 crate

- **Status:** accepted
- **Date:** 2026-12-17, amended and accepted 2026-12-24 (a trial first, with
  fixed go and stop numbers; what moves where; test support; kept folders);
  K6 amended 2026-12-25 (what "the same order of systems" means; accepted by
  merging); K5, K6 and K8 amended 2026-12-25 (how it was carried out; accepted
  by merging)
- **Deciders:** Cedric (2026-12-24); accepted with the merge of #2637.
- **Relates to:** [ADR 0001](0001-engine-choice.md) (Bevy only in the client),
  [ADR 0009](0009-sprite-colours-in-a-storage-buffer.md) (its code moves
  here), [ADR 0017](0017-simulation-state-and-profile-rules.md) (the guard
  counts these crates together),
  [ADR 0018](0018-client-engine-boundaries.md) (`engine/`);
  [ARCHITECTURE.md](../ARCHITECTURE.md); WORKPLAN S8 (`sim_link`), S10
  (`plugins`, `app`), TOOL-30 and INT-01 to INT-11; AGENTS.md "Builds" and
  "Freezes".

## Context

`sta64` is the game client and one compilation unit. Sizes on 2026-12-24
(`5dffdd08e`, comments and blank lines included): 237.8k lines under `src/`,
of which 109.1k (46 %) are test code, and 3,329 `#[test]` functions. On
2026-12-17 it was 217.7k lines.

| Module | Lines | | Module | Lines |
|---|---|---|---|---|
| render | 82.5k | | map | 3.5k |
| ui | 72.6k | | bench | 3.3k |
| frontend | 27.2k | | media | 2.6k |
| game | 11.0k | | save | 2.1k |
| audio | 8.8k | | footage | 1.7k |
| input | 8.2k | | mcp, `sim_link` | 1.4k each |
| editor | 4.5k | | cheats 1.2k, viewer 1.0k, engine 0.4k | |

Any edit anywhere recompiles all of it. Builds on the shared machine run at
`--jobs 2` with two heavy slots because of memory, so this crate is the queue
everyone waits in. The slow part is building the tests, not checking: after one
changed line, about 4½ minutes before the tests start (median of 21 builds on
a quiet machine), against 43 to 58 seconds for a check. The largest compiler
process takes about 11 GB. The sampler did not name the crate; it is almost
certainly this one.

**The modules form one dependency cycle.** Counted as `crate::<module>`
references, 19 top-level modules are in one cycle in production code, 20 with
tests. Without the hub modules (`app`, `clock`, `sim_link`, `viewer`,
`platform`) 14 remain. The main pairs, production references in each
direction (files):

| Pair | A → B | B → A |
|---|---|---|
| render ↔ ui | 69 (21) | 41 (18) |
| input ↔ ui | 48 (10) | 72 (16) |
| frontend ↔ ui | 267 (24) | 53 (11) |
| map ↔ render | 114 (2) | 56 (33) |
| render ↔ viewer | 68 (34) | 15 (1) |

What each new crate would read from above itself today, production code:

| Layer | References | Different items | Files | In tests |
|---|---|---|---|---|
| shared (`app`, `clock`, `sim_link`, `engine`) | 21 | 14 | 2 | 5 |
| render | 244 | 76 | 55 | 224 |
| ui and input | 202 | 81 | 44 | 228 |

Most of these are shared state kept in the module that first needed it:
`viewer::Mounted`, `map::MainCamera` and `MatchEntity`, the team colours,
`ui::presentation::CineractiveState`, `ui::profile::UiProfile`,
`frontend::screens::Settings`, `game::flow::match_running`. Twelve items make
up 144 of render's 244 references. The other 64 are used one to four times
each, and each needs its own small decision.

**Is it easy to reverse?** No file, save, replay, protocol, content or mod
format changes. But the moves touch hundreds of files, every open branch in
`crates/sta64/` has to rebase across them, and merging the crates back later is
the same work again. That cost is why this is an ADR. K8 makes the payoff a
measurement before any of the cost is paid.

## Decision

**K1. Target: four crates, bottom to top.** `sta64_shared` (K3),
`sta64_render` (`render/`), `sta64_ui` (`ui/` and `input/` together: they
import each other 120 times in production code) and `sta64` (everything else,
K2). Each depends only on the crates below it. The bottom crate is called
`sta64_shared`, not `sta64_core`, because `sta_core` already exists and the
two names would be mixed up.

**K2. The binary crate `sta64` keeps the assembly.** `main.rs`, `lib.rs`
(`run`), `plugins.rs` (the one place that adds plugins per mode), `platform`
and the Android entry, `crash_report`, `shutdown`, `maintenance`,
`diagnostics`, `bench`, `mcp`, `footage`, `capture`, `placement`, `save`,
`editor`, `cheats`, `viewer`'s model viewer, frontend, game, map, media and
audio. Audio stays here; it is not a fifth crate. The integration tests in
`crates/sta64/tests/` stay.

**K3. What goes down, and where.**

- **`sta64_shared` is data and ordering, not features.** It holds `app`
  (`GameSet`, `AppState`, `Mode`, `configure_sets`, `LaunchConfig`, its parser
  and the plain option types it names), `clock`, `sim_link`, `engine/`
  (ADR 0018 B1: plain Rust that imports nothing from the client) and `shared/`,
  the home of the shared state named in Context: `Mounted`, team colours,
  cameras and match markers, local player, cineractive state, settings,
  `UiProfile`, key bindings, hovered unit, run conditions such as match-running
  and editing, notices and translated text. Its rule: components, resources,
  messages, states, system sets, run conditions and pure functions, plus the
  sim link as the one plugin. No drawing, no windows or panels, no asset file
  formats. A type moves in only when a crate other than its owner reads it. The
  owner keeps the systems that write it.
- **Text and picture drawing goes down into `sta64_render`.** Render draws
  with code that lives in `ui/` today: the bitmap-font text
  (`sprite_font.rs`, `stock_font.rs`), the picture tables (`gui_sprites.rs`)
  and the fog pattern reader in `radar_fog.rs`. This is drawing, so it does not
  belong in `sta64_shared`. The first three files are about 5.3k lines with
  their tests. What they use themselves (the HUD fit rule, the vector font)
  goes down before them.
- **The rest is handed in.** `render/strategic.rs` is the only render file that
  reads the HUD's own state. It gets the facts it needs from the ui side.
- **`sim_link`'s 21 upward reads are turned round.** The facts it needs (unit
  selectable, control groups, stepping held by deployment, editor or bench,
  seat control) come in as shared resources or run conditions that the upper
  crates set.

**K4. Visibility.** In the new crates `pub(crate)` is the default; `pub` only
for items another crate uses. Each new crate sets
`[lints.rust] unreachable_pub = "warn"`, so CI's clippy with `-D warnings`
refuses a `pub` that no other crate can reach. No glob re-exports
(`pub use x::*`) across crate roots. Every `pub` item in `sta64_shared` has a
doc comment saying who writes it.

**K5. Folders and paths stay.** A folder keeps its name inside its new crate:
`crates/sta64/src/render/…` becomes `crates/sta64_render/src/render/…` with a
short `lib.rs` above it, and in the same way `sta64_ui/src/{ui,input}/…`. So
`crate::render::…` paths, relative `include_str!` depths,
`pub(in crate::render…)` and `render/…` shader names stay valid, and nearly
every file is a pure rename. Files under `crates/sta64/assets/` that a moved
module includes by relative path move with it. The crates above declare the
modules at their root (`use sta64_render::render;`,
`use sta64_shared::{app, clock, engine, shared, sim_link};`), so code that did
not move does not change. These lines are the modules' names, not a
compatibility layer; they stay. The `pub use` lines that keep an old place
valid while a type has moved to `shared/` are temporary. A small PR of its own
right after the render move removes them (INT-11), also when the split stops
there.

**K6. Small steps in place, then one crate per PR, with short freezes.**

- **In place** (INT-01 to INT-05, INT-08, INT-09, INT-11): ordinary PRs, each
  revertible on its own. A test that scans the sources keeps `shared/` and
  `render/` free of upward imports until the crate border does it. It does the
  same for `ui/` and `input/` from INT-09 on.
- **The moves** (INT-06 shared, INT-07 render, INT-10 ui and input): a `git mv`
  of whole files, then `Cargo.toml`, visibility, the root lines, and the CI,
  tool and document paths that name what moved; nothing else. The PR body shows
  `git diff -M --name-status origin/main` with an `R` line for every moved
  file.
- **Freeze:** up to one day each for INT-07 and INT-10; some hours for INT-03
  and INT-06; none for the others. It is announced in the package's issue
  (label `lane:int`) a day ahead, with the date and
  `**Freeze:** crates/sta64/src/<module>/ until this issue closes.` It starts
  when the PR is marked ready and ends at its merge. Branches open in the
  frozen path rebase after it; git follows the renames. A branch that added a
  file in the old path moves it by hand. No move starts while another one's
  freeze is open.
- **Nothing changes in play.** Every PR shows: the same number of tests before
  and after, summed over the crates; the sim-only digest test and the golden
  scenarios unchanged; the systems in the same order, as defined below; the
  frame tests of `crates/sta64/tests/` equal before and after (they need a
  graphics card and an install, so they run on a developer's machine, not in
  CI). The moves also run with `full-ci`, because embedded paths and the
  Android and Windows builds are platform risk.
- **What "the same order of systems" means** (amended 2026-12-25; accepted by
  merging). Before, K6 asked for the systems per `GameSet` in the same order.
  Bevy cannot give that: it keeps only a declared order (`.before`, `.after`,
  `.chain`, ordered sets) and starts all other systems in an order that can
  change when a system or a set is added anywhere. Every PR now shows
  instead:
  - the declared order is unchanged, except for additions the PR names;
  - every pair of systems that shares data, one of them writing it, without a
    declared order, and that starts the other way round than before, is
    settled: if the order can change what is drawn, heard, chosen or
    simulated, the PR declares the order `main` had, with the reason in one
    line; if not, the pair is named as harmless, with the reason.

  Where the launch modes disagree, the order `main` has after a start through
  the front end counts.

  Two systems that share no data may change places; neither can see the
  other's work. The rule is stricter than before in one point: an order that
  matters becomes a declared one instead of holding by chance.

**K7. CI, tools and Cargo features.**

- **Every `sta64*` crate names the same Bevy features.** `sta64` asks for
  `dds`, `png` and `jpeg` on top of the workspace's set. A crate that asked
  for a different set would make Cargo rebuild Bevy whenever somebody switches
  `-p`, which costs more than the split gains. INT-06, INT-07 and INT-10 each
  show that switching `-p` between the crates rebuilds no outside crate.
- **Test support gets a home.** A crate's `#[cfg(test)]` helpers are invisible
  to other crates. The lock for GPU tests (`bench::frames::gpu_serial`) moves
  to `sta_testkit`, which has no Bevy and is a dev-dependency already.
  `testsupport.rs` cannot move there: it uses `sta_content::Profile`, and
  `sta_testkit` must not depend on `sta_content`, whose own tests use it. It is
  deleted instead. It needs the profile only for a transition rule, by which
  the client's tests still accept the old general variables
  (`STA64_TEST_INSTALL`, `STA64_TEST_MOD`); everything else in it is in
  `sta_testkit` under the same names. INT-04 ends that rule, the client's tests
  call `sta_testkit` directly, and from then on they need the variable of the
  kind of install ([GATED_TESTS.md](../GATED_TESTS.md)). `is_software_adapter`,
  which the bench uses in production, moves to `sta64_shared`. Tests that need
  the whole map or match move up into `sta64`.
- **`ci.yml`:** the path filter widens from `crates/sta64/` to
  `crates/sta64(_[a-z]+)?/`. The `core crates` job excludes every `sta64*`
  crate. The `sta64` job builds, tests and lints all of them, and the codegen
  override (`[profile.release.package.sta64]`) is written for each.
- **Tools that name the crate or its paths:** `tools/engine_deps.py`,
  `tools/test_engine_policy.py`, `tools/run-gated`,
  `tools/third_party_notices.py`, `tools/hud_cfg_audit.py`. Each move updates
  the ones it breaks. `tools/agent-cargo` needs no change: it classes every
  crate whose manifest names `bevy` as heavy.
- **AGENTS.md:** INT-06 changes the lines that name `sta64` as the one Bevy
  crate: in "Finishing" the paths that make CI run the `sta64` job and what that
  job builds, in "Builds" which crates are heavy, with one new line, to test the
  `sta64*` crate you changed and not only `-p sta64`. The exact lines are in the
  text of #2637.

**K8. A throwaway trial comes first, and its numbers decide.** Before
any of INT-01 to INT-11, the three lower crates are cut out roughly on a branch
that is never merged (TOOL-30). Stubs are allowed; it must compile, not play.

*What is timed:* the build of the tests after one changed line in render, and
after one in ui: `test -p <crate> --lib --no-run`, today with `-p sta64`. Same
machine, nothing else building, `tools/agent-cargo` as it is, a different
change each time so that the shared compile cache does not answer, median of
five runs. Each case runs once plain and once with `--incremental`. Beside it:
the peak memory of the largest compiler process, by crate name.

| Result | What happens |
|---|---|
| Render **and** ui each at least 40 % faster, and the largest process at least 30 % smaller | **Go** |
| Render or ui less than 25 % faster | **Stop** |
| In between (the slower of the two gains 25 to 40 %) | Go only if the largest process is at least 30 % smaller, otherwise stop |
| `--incremental` alone, without a split, brings the loop under two minutes, and the split would not lower memory | **Stop**, and make `--incremental` the habit |
| Both at least 40 % faster, but the memory goal missed | Not a go by itself: Cedric decides on the numbers |

Plain runs decide the percentages; a stop row wins over any other.

The trial also records a change in render tested in ui (the bad case), all
client tests from warm, a build in an empty folder, the memory of all compiler
processes at one moment, and the CI times of a draft PR. These are reported and
do not decide on their own. The result goes into the trial's issue in a few
lines. On a stop, a PR amends this ADR to say so and removes INT-01 to INT-11
from WORKPLAN.

After INT-07 the same cases are timed again on `main`, before INT-08 starts.
If the test build after a change in render is less than 25 % faster, INT-08 to
INT-10 are dropped.

*Amended 2026-12-25:* INT-08 and INT-09 ran beside INT-03 to INT-07, then came
INT-10, and INT-11 last. Cedric dropped the second timing in favour of going
ahead, and let the steps follow each other without the day's notice of K6.

**K9. Embedded shader paths.** Embedded assets are keyed by crate, so
`embedded://sta64/render/…` becomes `embedded://sta64_render/render/…`; only
the first part changes. The developer shader-shadow lookup (unstable, not a
mod contract) keeps its `shaders/render/…` file paths: `shader_shadow.rs` maps
the prefix.

## Alternatives considered

- **Leave one crate; rely on `--incremental`.** Measured at 3.5 to 9 times
  faster edit cycles on one crate (AGENTS.md, "Builds"), at no structural cost.
  Nobody has compared it for the client's test build. K8 does, and stops the
  split if it is enough.
- **A crate per top-level module now.** Fourteen modules are in one cycle;
  breaking all of it before any benefit is weeks of churn across every lane.
- **Split ui below render.** Both read each other. Render's reads are mostly
  state that belongs in `sta64_shared` or drawing code that belongs in render;
  ui's reads are render's own products.
- **Measure after the shared crate exists** (this ADR's first version). By then
  most of the untangling is paid for. A rough trial answers the question
  earlier.
- **A `test-support` feature on the shared crate.** A build with the feature
  and one without it would compile the crates above it twice.
- **`dynamic_linking` (`--features dev`) instead.** Speeds up linking only.

## Consequences

**What should get faster** (estimated from line counts, not measured): tests
after a change inside render or ui, from about 4½ minutes to about 1½ to 2. A
change in frontend, game or map also stops rebuilding render and ui. The
largest compiler process should shrink to about half.

**What does not get faster:**

- Building the game after a change in render: everything above it is rebuilt.
- A change in the simulation, in content or in `sta64_shared`: the whole client
  is rebuilt, as today.
- All client tests together. That gets slower, by up to about a third more
  lines compiled, because ui's tests also need render as a library.
- The first build in an empty folder, which Bevy and other outside crates
  dominate.
- PR runs in CI: about the same.

**Other effects:**

- Two large compiler processes can now run at once under `--jobs 2`. Memory
  for a full build therefore falls less than the largest single process does.
- Players and modders notice nothing.
- The compiler starts to refuse imports in the wrong direction. The split does
  not tidy anything inside a crate.
- The likeliest visible mistake is a changed order of systems, which is why K6
  asks for the comparison.
- ADR 0001's "only the `sta64` crate has to change" becomes "only the `sta64*`
  crates"; ARCHITECTURE.md and the Bevy upgrade checklist likewise, with
  INT-06.
- 654 mentions of `crates/sta64/src` in 88 files (`docs/` and AGENTS.md); each
  move updates the ones for its files (ui 310, render 169, input 23). The one in
  AGENTS.md is an example and stays.
- ADR 0018 is not changed by this. Its `engine/` folder moves whole into
  `sta64_shared` with INT-06; its modules become `pub` there. Only the
  path in B1 changes.
- Nothing here needs [ADR 0013](0013-presentation-as-data.md). `UiProfile`
  moves as it is; if it is retired later, it is retired there.
- Stopping after any PR leaves working code. After INT-05 it is still one
  crate, but render no longer reaches upward and a test keeps it so.

## Open questions

None. The four of the first version are answered: the bar for going on is K8;
what goes into the shared crate and what into render is K3, with ui and input
as one crate; the freezes last up to one day each for INT-07 and INT-10 and
some hours for INT-03 and INT-06, and are announced a day ahead (K6); audio
stays in `sta64` (K2).
