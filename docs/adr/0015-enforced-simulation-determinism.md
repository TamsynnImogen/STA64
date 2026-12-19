# ADR 0015: Enforced simulation determinism

- **Status:** proposed
- **Date:** 2026-12-17
- **Deciders:** Cedric and Tammy. It guards ADR 0002, which is foundational
  and shared by every lane, so both approve. Accepted when both approve this
  PR; not binding before.
- **Relates to:** [ADR 0002](0002-deterministic-simulation.md), which it
  enforces and does not change: no rule of 0002 is added, removed or
  reworded here; [ADR 0005](0005-network-after-net-01.md) N6;
  [ADR 0010](0010-save-and-load.md) V4; [ADR 0012](0012-vendored-patched-lua.md);
  `docs/WORKPLAN.md`, "Determinism rules" and TOOL-06;
  `crates/sta_core/clippy.toml`, `crates/sta_sim/clippy.toml`

## Context

ADR 0002 forbids floats in simulation state, hash-ordered iteration, clocks
and any randomness but the one seeded generator. Replays (seed plus command
log), lockstep play, desync detection (N6) and saves rebuilt by re-running a
mission (V4) all depend on that promise.

Part of it is already mechanical. `sta_core` and `sta_sim` carry matching
`clippy.toml` files that disallow `HashMap`, `HashSet`, the `f32`/`f64`
transcendental methods and `Instant::now`/`SystemTime::now`, and CI runs
`cargo clippy --workspace --exclude sta64 --all-targets -D warnings` on every
PR. Eleven `golden-*` bench scenarios pin digests and run on all four
operating systems on every push to `main` (TOOL-06).

The rest is convention and review: nothing stops an `f32` field in state, float
arithmetic that feeds state, an RNG crate, or any of this in `sta_ai`. Measured
on `main` at 3d4638ec5 (lines naming `f32`/`f64` outside test files and inline
test modules):

- `sta_sim`: 18 lines in 11 files, plus 3 in `specials/fixture.rs` (a fixture
  compiled into the library). Of these, 11 are `f64` constants or literals
  used only through `Fixed::from_f64` (`MIN_ALIGN`, `MAX_TURN_RATE`,
  `DEFAULT_ATTACK_POWER`, `DIAGONAL_FALLOFF`, two beam break factors, pi, the
  `atan2` coefficients and three defaults); 6 are float arithmetic or float
  storage that feeds state (the match build-time factor held as `Option<f32>` in production state
  and applied in single precision, a recycle time scaled by it, and a disable
  duration computed in `f64`); 1 turns two `Fixed` values into a whole-number
  label through `f64`. `sta_sim` also calls `Fixed::from_f64` on 88 lines, 73
  of them with a literal argument.
- `sta_core`: 11 lines in 2 files, all conversion functions (`Fixed::from_f64`,
  `to_f32`, `Vec3::from_f32`/`to_f32`, `seconds_to_ticks`).
- `sta_ai`: 1 line (an `f64` constant table read through `Fixed::from_f64`);
  6 `from_f64` lines. No `HashMap`, clock or RNG.
- `sta_mission`: 436 float lines, which is expected (Lua numbers are `f64`);
  6 lines in 5 files call `powi` or `sqrt` from `std` rather than the pinned
  `libm` its `math` module uses; one file (`playthrough.rs`) uses `HashMap`.
- No covered crate depends directly on an RNG crate; `getrandom` reaches
  `sta_sim` transitively through `sta_vfs`.

Is this easy to reverse? The lint itself is: one revert removes it, and no
save, replay, protocol, content or mod format changes. It is recorded as an
ADR because of what it guards, and because it sets rules every PR in the sim
crates must pass from then on: which crates are held, what is banned, and how
an exemption is written and accepted.

## Decision

**E1. Clippy is the mechanism.** The rules are enforced by clippy in the
existing `core crates` CI step; no new job, tool or toolchain. Two parts:

- per-crate `clippy.toml` files with `disallowed-types` and
  `disallowed-methods` (E3). They stay per crate: clippy reads the
  `clippy.toml` nearest the crate's manifest, and a workspace-root file would
  also bind `sta64` and the format crates, which use floats and hash maps
  legitimately. The crates in E2 that take the full list carry the same
  lists, and a check run in CI fails when they differ;
- `#![cfg_attr(not(test), deny(clippy::float_arithmetic))]` at the root of
  each crate that takes the float rule. Float arithmetic in library code is an
  error; the crate's own test build is exempt by construction.

**E2. Covered crates.**

- `sta_core`, `sta_sim` and `sta_ai`: every rule in E3. `sta_ai` is included
  because ADR 0010 V4 checks controller output against a save by re-running
  it.
- `sta_mission`: the hash, clock, RNG and platform-maths rules; not the float
  rule. Lua numbers are `f64` by design and ADR 0012 governs the script side;
  maths goes through the pinned `libm`, as `math.rs` already does.
- Not covered: `sta_content` (the load boundary, where `f64` values become
  `Fixed`; its content digest does not depend on map order), `sta_net`
  (transport: clocks, entropy and floats are legitimate there, and it carries
  only commands and snapshots whose types `sta_sim` defines), `sta_bench`,
  `sta64` and the format crates.

**E3. Banned in covered crates:**

- types: `std::collections::HashMap`, `HashSet`, `hash_map::RandomState`,
  `std::hash::RandomState`, and the same maps from `hashbrown` should one
  become a dependency (iteration order follows the hasher);
- methods: the existing `f32`/`f64` transcendental list (`sin` to `mul_add`,
  `sqrt`, `powi`, `powf`), `Instant::now`, `SystemTime::now`,
  `std::thread::spawn`; in `sta_sim` and `sta_ai` also a run-time
  `Fixed::from_f64` (E5);
- float arithmetic in library code (E1, `float_arithmetic`);
- RNG and entropy crates as direct dependencies (`rand`, `getrandom`,
  `fastrand` and the like), checked against each covered crate's
  `[dependencies]` by the same CI check as E1. Code can only name crates it
  depends on directly, so a transitive `getrandom` does not matter.

**E4. Exemptions.** Three kinds, no others:

- tests: inline test modules are exempt from `float_arithmetic` (E1); a test
  module or file that needs platform maths as a reference carries
  `#![allow(clippy::disallowed_methods)]` with a comment, as four do today;
- the load and presentation boundaries: an item that converts at a boundary
  (`Fixed::from_f64`, `to_f32`, `seconds_to_ticks` in `sta_core`; the binding
  layer of `sta_mission`) carries
  `#[expect(clippy::<lint>, reason = "<which boundary>")]` on the smallest
  item. `expect`, not `allow`, so an exemption that no longer applies fails
  the build;
- nothing else in non-test code. A new `expect` in a covered crate is listed
  in the PR body under "Determinism exemptions" with its reason, and the
  reviewer approves each one explicitly.

**E5. Constants are `Fixed` constants.** An `f64` constant or literal that
only becomes `Fixed` is written as a `Fixed` constant, made at compile time
by a `fixed!` macro that expands to an inline `const` block over a `const`
conversion (the compiler evaluates it the same on every host). `Fixed::from_f64`
at run time is disallowed in `sta_sim` and `sta_ai`: inside the step a value
arrives already in `Fixed`, from content or from a command. `MIN_ALIGN`,
`DEFAULT_ATTACK_POWER`, `DIAGONAL_FALLOFF` and their kind therefore become
`Fixed` constants; their values do not change.

**E6. The lint lands only at zero violations.** No allow-list file. The PR
that turns a rule on for a crate fixes or exempts (E4) every violation in the
same PR. The set is small enough: about 20 lines in `sta_sim`, 11 boundary
lines in `sta_core`, 1 in `sta_ai`, and in `sta_mission` 6 maths lines and
one file of `HashMap`. Order: `sta_core`, `sta_sim` and `sta_ai` together;
`sta_mission` after.

**E7. Run-time cross-check (separate decision; accepting E1 to E6 does not
need it).** No new CI job: the TOOL-06 golden digests on the four-OS `main`
matrix stay the cross-platform check. One golden scenario that runs a mission
script through `sta_mission` is added, since none of the eleven does today. A
committed replay cannot serve: until the first alpha its build fingerprint
refuses it after any sim source change.

## Alternatives considered

- **A grep or script gate.** Fast and toolchain-free, but blind to types:
  it misses aliases, re-exports, `use ... as`, inferred `f32` locals and
  arithmetic on values whose type is not written, and flags comments and
  strings. Kept only for the file-equality and dependency check in E1 and E3,
  which are plain text.
- **A dedicated lint crate (dylint).** Could express "no float field in a
  state type" exactly, but needs its own nightly toolchain and driver build in
  CI, and its own maintenance. Revisit if E1 to E3 miss a real case.
- **Lint with an allow-list, fix later.** Faster to land, but an allow-list in
  a shared file is a merge hotspot and tends to stay. The measured set is
  small enough to fix first (E6).
- **`disallowed-types` on `f32`/`f64` themselves.** Would also catch float
  fields in state, but flags every boundary signature and every test helper,
  and whether clippy resolves primitive paths there must be checked on the
  pinned toolchain. Left as an open question; `float_arithmetic` covers the
  arithmetic, which is where results diverge.
- **Cross-OS replay exchange in CI** (record on Linux, play on the others).
  Adds dependencies between matrix jobs and checks nothing the goldens do not.

## Consequences

- PRs in covered crates fail CI on a banned item; fixing usually means
  `Fixed`, `BTreeMap`/`BTreeSet`, the sim `Rng` or the tick count.
- Every exemption is visible in the source (`expect` with a reason) and in
  the PR body.
- `docs/WORKPLAN.md` "Determinism rules" rule 2 already says
  "clippy-enforced"; once E1 to E6 land the same can be said of rules 1, 3
  and 5. A docs PR updates that wording; ADR 0002 itself is not edited.
- Follow-up work (WORKPLAN rows to be added by their own PRs):
  - *Determinism lint, sim crates.* Owns the three `clippy.toml` files, the
    crate roots, `Fixed`'s `const` conversion and `fixed!`, and the 18 + 3
    `sta_sim` lines, 11 `sta_core` lines and 1 `sta_ai` line; adds the
    equality and dependency check. Needs this ADR accepted and an answer to
    open question 1. Done when clippy passes with the rules on and the golden
    digests are unchanged.
  - *`fixed!` sweep.* The 73 literal and 15 other run-time `from_f64` calls in
    `sta_sim` and the 6 in `sta_ai`. May be the same PR as the one above.
  - *Determinism lint, `sta_mission`.* `clippy.toml`; the 6 maths lines to
    `libm`; `playthrough.rs` to `BTreeMap`.
  - *Mission golden scenario* (E7), in the TOOL lane.

## Open questions

1. The build-time factor is stored as `f32` and multiplied in single precision
   because the original engine does. A single IEEE multiply is correctly
   rounded and so the same on every target, but it breaks ADR 0002 rule 1 as
   written. Should it become an exact integer or `Fixed` computation that
   reproduces the same rounding (preferred here), or a reviewed E4 exemption?
   The same applies to the disable duration computed in `f64`.
2. Should `sta_content` take the hash rule (not the float rule)? It is the
   load boundary but builds the content the digest covers; eight of its files
   mention `HashMap`, some only in tests.
3. Does a ban of `f32`/`f64` as types (Alternatives) belong in a later
   amendment, once its behaviour on the pinned toolchain is checked?
4. Is E7 wanted now, later, or not at all?
