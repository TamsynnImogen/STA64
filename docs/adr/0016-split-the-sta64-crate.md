# ADR 0016: Split the sta64 crate

- **Status:** proposed
- **Date:** 2026-12-17
- **Deciders:** Cedric (repository owner) and Tammy (render and UI, the two
  areas that move first). Accepted when both approve this PR; not binding
  before. K8's go/no-go after the measurement is Cedric's.
- **Relates to:** [ADR 0001](0001-engine-choice.md) (Bevy only in the client),
  [ADR 0009](0009-sprite-colours-in-a-storage-buffer.md) and
  [ADR 0013](0013-presentation-as-data.md) (both change render and UI code
  that moves here); [ARCHITECTURE.md](../ARCHITECTURE.md); WORKPLAN S8
  (`sim_link`) and S10 (`plugins`, `app`); AGENTS.md "Builds" and "Freezes".

## Context

`sta64` is the only Bevy crate in the client and one compilation unit:
217,708 lines under `src/` (plus 2,253 in `tests/`), 2,945 unit tests.
By top-level module: render 74.1k, ui 67.7k, frontend 25.1k, game 10.9k,
input 7.0k, audio 6.4k, editor 4.1k, map 3.5k, bench 3.3k, media 2.6k,
save 2.1k, footage 1.7k, mcp 1.4k, cheats 1.2k, viewer 1.0k, and root files
(`sim_link.rs` 1.2k, `app.rs` 0.6k, `clock.rs` 0.5k, `lib.rs`, `plugins.rs`
and others). Item visibility today: 3,412 `pub` items against 635
`pub(crate)`; because the top-level modules are private, nearly all of that
`pub` is crate-wide in practice and says nothing about which API is meant.

Any edit anywhere in it recompiles all of it. Builds on the shared machine run
at `--jobs 2` with a few heavy slots because of RAM, so this crate is the
queue everyone waits in. Over the last month 475 of 904 commits touched
`crates/sta64/src`; by top-level module ui 222, render 212, frontend 75,
map 69, game 62, input 43, `sim_link` 32, audio 26. Of the commits touching
render or ui, 95 touched only render, 98 only ui and 67 both.

**The modules form one dependency cycle.** Counting `crate::<module>` paths
per top-level module, 20 of them are in one strongly connected component;
removing the hub modules (`app`, `clock`, `sim_link`, `viewer`, `platform`)
still leaves render, ui, input, game, frontend, map, audio, media, editor,
bench, save, cheats, capture and mcp in one. Mutual pairs, as references in
each direction (files):

| Pair | A → B | B → A |
|---|---|---|
| render ↔ ui | 82 (27) | 83 (26) |
| input ↔ ui | 94 (10) | 83 (23) |
| frontend ↔ ui | 218 (29) | 52 (14) |
| game ↔ ui | 77 (16) | 44 (19) |
| map ↔ render | 112 (3) | 89 (37) |
| render ↔ input | 26 (11) | 31 (7) |
| game ↔ render | 21 (5) | 13 (8) |
| frontend ↔ game | 23 (10) | 97 (14) |
| game ↔ map | 41 (14) | 31 (2) |
| render ↔ bench | 58 (24) | 66 (5) |
| render ↔ viewer | 84 (38) | 11 (1) |
| sim_link ↔ input, ui | 6, 1 | 25, 56 |

Most edges that point "down the wrong way" are shared state kept in the
module that first needed it: `viewer::Mounted` (used in 102 files outside
`viewer`), `viewer::TeamColours`, `map::MainCamera` and `MatchEntity`,
`render::units::LocalPlayer`, `ui::presentation::CineractiveState` (34 files
outside ui), `ui::profile::UiProfile`, `frontend::screens::Settings`,
`input::keys::KeyBindings`, `input::hover::HoveredUnit`,
`game::flow::match_running`, `editor::Editing`, and two GPU test helpers in
`bench::frames`. `sim_link` itself reads five upward types
(`input::select` selectability and control groups, the cinematic camera, the
admiral's log, `editor::play_mode`, `frontend::deployment::Deployment`,
`mcp::SeatControl`). `app::LaunchConfig` names option types from render and
bench.

**Is it easy to reverse?** No file, save, replay, protocol, content or mod
format changes (the one visible path, the developer shader-shadow lookup, is
kept by K9). But each move touches hundreds of files, every open branch in
`crates/sta64/` has to rebase across it, and once code is built against the
crate boundaries, merging the crates back is the same work again. That cost
is why this is an ADR and not an experiment; K8 makes the payoff an
experiment before most of the cost is paid.

## Decision

**K1. Target crate set: four crates, bottom to top.**
`sta64_core` (the seam, K3), `sta64_render` (today's `render/`),
`sta64_ui` (today's `ui/` and `input/` together: they import each other in
both directions about 90 times, and a split between them is not planned) and
`sta64` (everything else, K2). Each depends only on the crates below it.
Frontend, game, map, audio and media stay in `sta64` in this ADR: they sit at
the top, a frontend or game edit then rebuilds only `sta64`, and their
mutual cycles do not block anything. Further crates (audio, frontend) are a
later amendment, justified by the K8 numbers.

**K2. The binary crate `sta64` keeps the assembly.** `main.rs`, `lib.rs`
(`run`), `plugins.rs` (the one place that adds plugins per mode),
`platform` and the Android entry, `crash_report`, `shutdown`, `maintenance`,
`diagnostics`, `bench`, `mcp`, `footage`, `capture`, `save`, `editor`,
`cheats`, `viewer`'s model-viewer plugin, frontend, game, map, audio and
media. Its integration tests in `crates/sta64/tests/` stay.

**K3. `sta64_core` is data and ordering, not features.** It holds: `GameSet`,
`AppState`, `Mode`, `configure_sets`; `LaunchConfig`, its parser and the
plain option types it names; `clock` (`AnimClock`); the sim link
(`SimLinkPlugin`, `SimLink`, `SimEntity`, `SimEntities`, `SimMsg`,
`ContentRes`, `Selection`, `CommandQueue`, the sound request messages);
`Mounted` and the team-colour tables; and the shared state listed in
Context (cameras and match markers, local player, cineractive state,
settings, key bindings, hovered unit, match-running and editing run
conditions). Its rule: components, resources, messages, states, system sets,
run conditions and pure functions, plus the sim link as the one plugin. No
drawing, no UI, no file formats of its own. A type moves into it only when a
crate other than its owner reads it; the owner keeps the systems that write
it. `sim_link`'s upward reads are inverted: the facts it needs (unit
selectable, stepping held by deployment, editor or bench, seat control) come
in as core resources or run conditions that the upper crates set.

**K4. Visibility.** In the new crates `pub(crate)` is the default; `pub` only
for items another crate uses. Each new crate sets
`[lints.rust] unreachable_pub = "warn"`, so CI's clippy with `-D warnings`
refuses a `pub` that no other crate can reach. No glob re-exports
(`pub use x::*`) across crate roots. Every `pub` item in `sta64_core` has a
doc comment saying who writes it.

**K5. Paths stay valid by root aliases.** The crate that loses a module
declares it back at its root (`use sta64_render as render;` in `sta64`;
`use sta64_core::{app, clock, sim_link};` in the lower crates), so
`crate::render::…` paths in code that did not move still resolve. A move PR
therefore edits only the files it moves, and files outside it are unchanged.
These aliases are the modules' names, not a compatibility layer; they stay.

**K6. One crate per PR, history kept, short freeze.**
- Stage 0, in place, ordinary PRs, no freeze: move the shared types of K3 into
  `src/core/` and invert the upward edges, a few files per PR, each revertible
  on its own. Done when `src/core/` imports nothing else from `crate::` and
  `render/` imports only `core`; a unit test that scans the sources keeps
  that true until the crate boundary enforces it.
- Stage 1: `sta64_core` from `src/core/`, `app.rs`, `clock.rs`,
  `sim_link.rs`. Stage 2: `sta64_render` (after K8). Stage 3: `sta64_ui`
  (ui and input; needs ui and input free of upward imports, done like
  stage 0).
- Each stage PR is a `git mv` of whole files (`mod.rs` becomes `lib.rs`),
  then the edits: `Cargo.toml`, visibility, the root alias, nothing else. It
  is squash-merged like any PR, so every moved file must keep at least 50 %
  similarity; the PR body shows `git diff -M --name-status origin/main`
  with an `R` line for every moved file.
- Each stage has its issue (lane `int`) with
  `**Freeze:** crates/sta64/src/<module>/ until this issue closes.` The freeze
  starts when the PR is marked ready and ends at its merge, aimed at under a
  day. Open branches in the frozen path keep working and rebase after: git
  follows the renames, and with K5 the moved files barely change. A branch
  that added a new file in the old path moves it by hand. No stage starts
  while another stage's freeze is open.

**K7. CI and the build wrapper.**
- The PR path filter in `ci.yml` widens from `crates/sta64/` to
  `crates/sta64(_[a-z]+)?/`. The `core crates` job excludes every Bevy crate
  (`--exclude sta64 --exclude sta64_core …`), so it stays light. The `sta64`
  job builds, tests and lints all of `sta64*`; per-crate test selection is a
  later experiment.
- The PR codegen override (`[profile.release.package.sta64]` with
  `codegen-units = 16`, `opt-level = 1`) is written for each new crate too,
  or a PR build gets slower.
- `tools/agent-cargo` needs no change: it already classes every crate whose
  manifest depends on `bevy` as heavy. AGENTS.md "Builds" gains one line:
  test the `sta64*` crate you changed (`-p sta64_ui`), not only `-p sta64`.

**K8. Measure before stage 2; the numbers decide.** After stage 1, render is
extracted on a throwaway branch and timed against main on the same machine,
through `tools/agent-cargo` (`--jobs 2`, sccache on), each once without and
once with `--incremental`, median of five runs: `check -p sta64` after a
one-line body edit in a ui, a render and a frontend file; `test -p <crate>
--no-run` after the same ui edit (today `-p sta64`); a cold `build -p sta64`
with the dependency cache warm; peak resident memory of the largest rustc
(`/usr/bin/time -v`). Stage 2 goes ahead if the edit cases, weighted by last month's commit mix
(Context), are at least 25 % faster without `--incremental` or 15 % with
it, or peak rustc memory drops by at least 30 %, and the cold build is not
more than 10 % slower. Otherwise stage 1 stays, stages 2 and 3 are dropped,
and this ADR is amended to say so. The result goes into the stage 2 issue in
a few lines.

**K9. Embedded shader paths.** Embedded assets are keyed by crate, so
`embedded://sta64/render/…` becomes `embedded://sta64_render/…`. The
developer shader-shadow lookup (unstable, not a mod contract) keeps its
`shaders/render/…` file paths by mapping the prefix in `shader_shadow.rs`;
the handbook page that documents it changes in the same PR only if that
mapping is dropped.

## Alternatives considered

- **Leave one crate; rely on `--incremental`.** Already measured at 3.5 to 9
  times faster edit cycles, and it costs nothing structural. It is the
  baseline K8 compares against: if splitting adds little on top of it, the
  split stops after stage 1.
- **A crate per top-level module now.** Fourteen modules are in one cycle;
  breaking all of it before any benefit is weeks of churn across every lane.
- **Split ui below render.** UI reads render's sprite tables, render scale
  and local player; render reads UI's presentation state and profile. Both
  directions are about 80 references, but render's reads are state that
  belongs in core, UI's are render's own products.
- **`dynamic_linking` (`--features dev`) instead.** Speeds linking only, not
  type checking or codegen of the 218k-line crate; complementary.

## Consequences

- Expected benefit, stated plainly: a frontend, game or map edit stops
  recompiling about 150k lines of render and UI; a ui-only edit stops
  recompiling render; a render edit gains nothing (render, ui and `sta64` all
  rebuild). The four crates form a chain, so at `--jobs 2` there is no
  crate-level parallelism to win; pipelining helps little. Unit tests of one
  crate compile without the other crates' tests (render and ui hold 1,018
  and 1,024 of the 2,945). Smaller rustc invocations should lower peak
  memory, which is what limits heavy slots; that is a hope until K8 measures
  it. Cold builds stay dominated by Bevy and the other dependencies.
  Release builds use thin LTO, so cross-crate inlining is kept; dev builds at
  opt-level 1 may lose some inlining across the new boundaries.
- ADR 0001's "only the `sta64` crate has to change" becomes "only the
  `sta64*` crates", and ARCHITECTURE.md's "`sta64` is the only Bevy crate"
  likewise; amended in the stage 1 PR. ADR 0009, ARCHITECTURE.md's Bevy
  upgrade checklist and 237 path references in 75 files under `docs/`
  (152 in handbook `sources:` lines, 43 in `docs/todo/` and
  `docs/behaviour-changes/`) name `crates/sta64/src/…`; each stage updates
  the ones for the files it moves, and `tools/hud_cfg_audit.py` likewise.
- If ADR 0013 lands first, `UiProfile` is retired (P1, P12) and does not
  move into core.
- Follow-up packages (lane `int`, added to WORKPLAN by their own PRs):
  stage 0 cycle breaking (several small PRs), stage 1 `sta64_core`, the K8
  measurement, stage 2 `sta64_render`, stage 3 `sta64_ui` with its own
  cycle-breaking.

## Open questions

1. **Cedric:** are the K8 thresholds the right bar, and is peak rustc memory
   on its own (more heavy slots) enough reason to proceed?
2. **Tammy:** render and UI are where you have worked; does moving
   `CineractiveState`, `UiProfile`, `LocalPlayer` and the cameras into
   `sta64_core` fit how you see those types, and is ui plus input as one
   crate acceptable?
3. **Both:** may the stage freezes interrupt open render or UI work for up to
   a day each, or must each stage wait for a quiet window you name?
4. **Both:** should audio (6.4k lines, low churn) be a fifth crate once its
   ui and game imports are inverted, or stay in `sta64`?
