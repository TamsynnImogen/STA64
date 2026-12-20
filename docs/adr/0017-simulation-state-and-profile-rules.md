# ADR 0017: Simulation state in owned parts, profile rules resolved once, crate split deferred

- **Status:** proposed
- **Date:** 2026-12-17
- **Deciders:** Cedric (repository owner) and Tammy; this PR. R5 and R6 touch how
  mods declare rules, so both approve.
- **Relates to:** [ADR 0002](0002-deterministic-simulation.md) (digests);
  [ADR 0004](0004-modding-v1.md) D2, D5, D9, D10, D11;
  [ADR 0006](0006-fo-profile-detection-order.md); [ADR 0010](0010-save-and-load.md) V1, V10;
  [ADR 0011](0011-group-movement.md) G12 (`GroupRules::defaults(profile)`);
  AGENTS.md "Freezes", "Finishing" (`DEV_FORMAT`, `SIM_FINGERPRINT`), "Builds"

## Context

`sta_sim` is one crate of 317 files, about 127,000 lines (2026-12-17). 134
commits touched it between 2026-12-10 and 2026-12-17, 54 of them `lib.rs`.

**One flat state struct.** `Sim` (`lib.rs`) has 78 fields over 167 lines:
the world spine (tick, clock, RNG, entities), match setup, per-subsystem
state, mission-written state and transient flags side by side. 86 files add
`impl Sim` blocks, so every subsystem can read and write every other one's
state through `&mut self`. Nothing says who may mutate `weapons`, `specials`
or `switches`; a borrow of one field borrows all of them.

**Profile forks at call sites.** The six `Profile` variants (`Native`,
`Sta1Classic`, `Sta2Classic`, `Fo3`, `Fo4` for Roots, `FleetOps4`) are matched
where the behaviour happens. Counted with a script that separates test code
(files named `*test*` and `#[cfg(test)] mod` bodies) from production code:

| Where `Profile::` appears in `sta_sim/src` | uses | files |
|---|---|---|
| Behaviour forks in simulation code (`db.profile() == Profile::X` in an `if`, `matches!`, `filter`, or bound to a local bool) | 199 | 73 |
| Match-start resolution (`spawn.rs`, `start.rs`, `setup.rs`, objective set-up, replacement options) | 13 | 6 |
| Restore and compatibility gates (`snapshot.rs`, `replay.rs`, `save.rs` restore) | 10 | 3 |
| Profile key strings (`save.rs`) | 6 | 1 |
| Test code outside a `cfg(test)` module, fallbacks without content, a doc comment | 13 | 5 |
| **Production total** | **241** | **78** |
| Tests | 1,487 | 107 test files plus inline modules |

Production code also calls `profile().is_armada2()` 84 times and
`profile().has_fo_hook()` 31 times. Of the forks, 112 test for Armada I. 51
lines bind a local bool (`let armada_one = db.profile() == ...`) although
`group::a1::is_a1_profile` exists. A rule shared by several games is a list
of profiles at each site, so a new profile, or a mod wanting one game's rule
under another, means finding every site.

To build on: `sta_content::Features` (53 bool switches: profile defaults,
mod chain, per unit through `ContentDb::unit_features`); `sta_content::Rules`
(typed `RTS_CFG.h` rules, D9); resolved enums such as
`kinematics::Model::for_content` and `GroupRules::defaults(profile)`.
Profile, features and header rules are content-digest entries (D10), whose
hash goes into every `Sim::digest`.

**Module graph.** `crate::<module>` references between the 97 top-level
modules (production code): 435 edges and one strongly connected component of
62 modules holding every crate candidate (`combat`, `specials`, `economy`,
`production`, `movement`, `kinematics`, `nav`, `world`, `snapshot`,
`replay`, `view`, `command`). Two-way pairs include `combat`/`specials` (15
and 51 references), `combat`/`movement`, `movement`/`kinematics`,
`world`/`kinematics`, `economy`/`production`, `snapshot`/`replay` (through
`fingerprint`), and `command` and `view` with most subsystems. Inherent
`impl Sim` blocks must live in `Sim`'s crate, so the 86 files with them
cannot move out as they are.

**Reversibility (AGENTS.md).** A and B change no save, replay, protocol,
content or mod format (R3 and R12 make that a hard rule), and each PR can be
reverted alone. They still need a record: every later simulation PR is
written against the ownership rules and the ban on new forks, and after weeks
of work built on them a revert costs as much as the rewrite. C would change
`Cargo.toml`, CI and the fingerprint's source list (`crates/sta_sim/build.rs`)
and is harder to undo.

## Decision

### A. The state in owned parts

**R1. `Sim` holds the world spine and a fixed set of owned parts.** The spine
stays on `Sim`: `tick`, `clock`, `rng`, `units`, `labels`, `craft_names`,
`content`, `events`, and the rules value of R4. Every other field moves into
exactly one part. Names are placeholders; the first PR of each part fixes
them:

| Part | Fields | Owning module tree |
|---|---|---|
| `MatchSetup` | `players`, `ai_seats`, `idle_seats`, `appearance_factions`, `starts`, `regions`, `bounds`, `directors_cut`, `match_warp_off` | `setup`, `spawn`, `start` |
| `Objectives` | `victory`, `collect_latinum`, `match_flags`, `a1_hero_flags`, `planet_majority`, `defended_planets`, `assault` | `victory` and the objective modules |
| `MotionState` | `movement`, `groups`, `approach_warp`, `black_hole_drift`, `a1_maneuvers`, `watchdog`, `nav`, `confinement`, `wormhole_links`, `wormhole_transit`, `belts`, `region_states`, `mine_arrays` | `movement`, `group`, `nav`, `kinematics` |
| `CombatState` | `weapons`, `engagement`, `subsystems`, `zero_shield_holds`, `transports`, `dying`, `attack_modes`, `recrew`, `nebula_shields`, `team_changes` | `combat` |
| `SpecialsState` | `specials`, `automatic_specials`, `mine_cast` | `specials` |
| `EconomyState` | `economy`, `production`, `repairs`, `recycles`, `colonies`, `ship_upgrades`, `ferengi`, `replacements`, `ranks`, `start_effects` | `economy`, `production`, `repair` |
| `ConductState` | `alerts`, `autonomy`, `a1_exploration`, `fleet_ops4` | `alert`, `autonomy`, `orders` |
| `MissionState` | `scripted`, `switches`, `mission_switches`, `script_objects`, `craft_systems`, `script_draw`, `attrs`, `relations`, `perception`, `disabled_map_lights`, `script_paused`, `held_orders`, `script_order`, `game_speed_setting` | the script modules (V10 overrides) |

A part's fields are visible only inside its owning tree
(`pub(in crate::combat)` and the like). Profile-named state (`fleet_ops4`,
`a1_*`) keeps its place under A; B may rename it by rule.

**R2. Ownership and cross-part access.**

- Only the owning tree mutates a part; others use its `&self` and
  `&mut self` methods, never its fields.
- Work that spans parts splits the borrow at the facade:
  `let Sim { units, rng, combat, specials, .. } = self;` and calls a function
  taking exactly what it needs (`&mut CombatState`, `&mut Entities`,
  `&SpecialsState`, `&mut Rng`), plus a read-only context (`clock`,
  `content`, rules, `MatchSetup`, relations and perception) built once per
  phase. Functions take `&mut Sim` only in the facade: `step` and its phase
  order, command dispatch, the mission script API, digest, snapshot and view.
- The tick's phase order stays in `lib.rs`. New state goes into a part,
  never onto `Sim`; a new method touching one part is written on that part.
  Existing `impl Sim` blocks stay until their subsystem's PR converts them.

**R3. Digest and snapshot order is kept, byte for byte.** Neither walks the
struct: `Sim::digest` (`digest_with_cloak_tables` in `lib.rs`), the section
digests (`digest.rs`) and `Sim::snapshot` / `Sim::from_snapshot`
(`snapshot.rs`, a `Body` record then appended records) are hand-written
sequences of `hash_into` and `postcard` writes. Moving a field changes the
path in a call (`self.weapons` becomes `self.combat.weapons`), not the
call's position. Therefore:

- A PR under A changes paths only. It does not reorder, merge, wrap or skip
  any call in those four functions, nor move a call into a part's own
  `hash_into` unless that method makes the identical sequence.
- The compile-time guard `_every_sim_field_is_decided` (`digest.rs`)
  destructures `Sim` into its parts and each part exhaustively, so a new
  field still fails to build until its digest and snapshot place is decided.
  The `Entity` guard stays as it is.
- A deliberate order change is never part of A: it is its own PR that says
  it changes every digest and updates every pinned digest with the reason.
  Under the pre-alpha rule the formats stay at `DEV_FORMAT` and
  `SIM_FINGERPRINT` refuses older files, as for any simulation change.

### B. Profile rules resolved once

**R4. A rules value resolved at match start, in two layers.**

- `sta_content` resolves `ProfileRules` once when a `ContentDb` is loaded,
  from the profile, the database-wide `Features` and the typed header
  `Rules`, and exposes it as `ContentDb::profile_rules()`. The content layer
  already does this resolution in pieces (the profile tests inside
  `ContentDb` helpers, `GroupRules::defaults`), the client and the bench need
  the same answers, and `sta_content` is inside the fingerprint.
- `sta_sim` adds `MatchRules`: `ProfileRules` plus what the match options
  decide (`directors_cut` and `match_warp_off` move here from `MatchSetup`),
  resolved in `Sim::from_setup` and held on the spine. Simulation code reads
  `self.rules`, not `content.profile()`.

**R5. Granularity: one value per rule family, named for the behaviour.**
Where profiles differ in kind, the rule is an enum whose variants describe
the behaviour, each documented with the profiles that use it by default and
the evidence grade, in the form `kinematics::Model` already has
(`ShieldModel::SinglePool`, `RepairAlly::ConfirmedAlly | SameOwner | ...`). A
game's name appears in a variant only where the behaviour has no shorter
description. Numbers are `Fixed` or integer fields; a bool only for a true
on/off rule. Rules that change together because one engine does them together
are one enum, not several bools that must agree. No trait object per game.

**R6. Layering, per-unit overrides and mods.** Order: profile default, the
mod chain's database-wide declarations (`Features`, the header, the files D9
reads), the match options. A rule with a per-unit ODF key is read as
`rules.<family>(def)`: the unit's `unit_features(def)` or key, else the
match-wide value; never cached in `Sim` state. No new file, key or format
for mods: a mod declares rules as ADR 0004 allows, through the profile its
lineage detects (D5, ADR 0006), its legacy files and keys (D9) and
inheritance (D11), never code patches (D2). A new mod-declared rule is a
typed D9 key with a D10 digest entry, in its own PR.

**R7. Rules are neither hashed nor saved; their inputs are.** `MatchRules`
is a pure function of inputs that are already in every digest and snapshot:
the content hash (which covers `content:profile`, `content:features` and the
header rules) and the match options, which `hash_directors_cut` and
`hash_match_warp` hash and the snapshot saves. Those calls keep their
positions (R3) when the fields move into `MatchRules`. A snapshot recomputes
the rules on load after the content hash check. A rule input that is not yet
a digest entry must become one (D10) in the PR that adds it; that PR changes
content hashes and is a behaviour PR, not part of B.

**R8. No new profile forks in `sta_sim`.** Outside the resolution code, no
production code in `sta_sim` matches `Profile::` or calls
`ContentDb::profile`, `Profile::is_armada2` or `Profile::has_fo_hook`.
Exempt, each with a one-line reason: restore and compatibility gates for old
formats, the profile key strings of saves, tests.

- Until the migration ends, CI fails a PR that raises the count of
  production `Profile::` and `.profile()` uses in `crates/sta_sim/src`
  above the count at its merge base (computed in CI on both commits; no
  committed number, so no shared file). Reviewers refuse new forks.
- When the count reaches the exempt set, those three methods go into
  `crates/sta_sim/clippy.toml` `disallowed-methods` beside the determinism
  rules, with `#[allow]` and a reason on the exempt sites.

### C. Crates

**R9. Splitting `sta_sim` into crates is deferred** until A and B are
complete, and then happens only if measured to pay. With the 62-module cycle
and the inherent `impl Sim` blocks, a split now rewrites most of the crate.
Under `--jobs 2` separate crates buy little parallelism; the gain would be
skipping untouched crates on an edit, and opt-in incremental builds already
make edit cycles 3.5 to 9 times faster (AGENTS.md, "Builds"). Gate: a
prototype split of one leaf part, timed with `tools/agent-cargo` on a
one-file edit (check and test of the changed crate) against the single crate
with `--incremental`, shows a clear gain (open question 3). A split then
needs its own ADR or an amendment, and adds the new crates to the
fingerprint's source list.

### Migration

**R10. Staged PRs, one part or one directory each.** Order: R1 and R2 per
part, smallest first (`Objectives`, `MatchSetup`), the large ones
(`CombatState`, `SpecialsState`) last; then R4 adds the rules types and
resolution with no call site changed, and turns on R8's ratchet; then one PR
per directory (`combat/`, `specials/`, `movement/`, ...) converts its forks,
after that directory's A PR has merged. A PR either moves state or replaces
forks; it never also changes behaviour, and it carries no
`docs/behaviour-changes` file because nothing changes.

**R11. Short freezes, mechanical rebases.** Each A PR declares a freeze in its
issue on the files it rewrites (`lib.rs`, `digest.rs`, `snapshot.rs`, the
owning tree), meant to last under one working day from ready to merge. Its
body carries the path rewrite as a script (`self.weapons` to
`self.combat.weapons`) that in-flight PRs run to rebase; the rewrites are
mechanical edits under "Idle claims". No PR in flight waits for B: until its
directory is converted it keeps its profile tests, and the ratchet counts
only additions over its merge base.

**R12. Hard rule: a refactor changes no digest.** An A or B PR shows on its
branch: the 13 pinned digest constants in `sta_sim`'s tests unchanged; the
fixtures in `crates/sta_sim/tests/fixtures` replaying to their recorded full
and section digests; snapshots byte-identical to `main`'s except the
fingerprint trailer; `sta-bench golden --against` goldens recorded on `main`
passing for every profile whose install the author has (stated without
values; goldens stay outside the repository). A PR that changes any digest
is not a refactor and is split.

## Alternatives considered

- **Leave the layout.** Every simulation PR keeps editing `lib.rs` and adding
  profile lists at call sites; each new rule family adds sites to find.
- **One trait per game** (`impl ProfileBehaviour for ArmadaOne`). Games share
  rules in families (Roots runs the Armada II code with patches), mods choose
  per rule, and a trait per game invites whole-game forks; per-family enums
  compose.
- **Bools only, extending `Features`.** Cannot say three behaviours, and
  rules that must agree drift apart. `Features` stays the per-unit switch
  surface that ODF keys set; enums are resolved from it.
- **Hash or save `MatchRules`.** It is derived from inputs that are hashed and
  saved; storing it would add a format record and a second source of truth.
- **Crates first.** Blocked by the inherent impls and the 62-module cycle;
  measured benefit unknown (R9). Bevy's ECS is excluded by ADR 0001.

## Consequences

- Proposed packages (WORKPLAN rows by their own PRs, next free SIM and TOOL
  numbers): one per R1 part; the rules types with the CI ratchet; one fork
  conversion per directory group (`combat`; `specials`; `movement`,
  `kinematics`, `nav`, `group`; `economy`, `production`, `repair`; the
  rest); the R8 clippy switch; the fork count script; the R9 measurement.
- `docs/ARCHITECTURE.md` ("Simulation rules", "Content profiles") gets a
  paragraph on parts and rules with the first A PR. No handbook change.
- Briefs for simulation work cite R2 and R8.

## Open questions

1. Is `sta_content` the right home for `ProfileRules` (R4), or should all of
   it live in `sta_sim` so content stays data only?
2. Part names and the place of `fleet_ops4`, `start_effects`, `mine_cast`
   and `team_changes` (R1).
3. The R9 threshold: what edit-cycle gain justifies a split (for example a
   third off the median check-and-test time of the changed crate)?
4. Freeze windows (R11): fixed hours announced in advance, or as soon as a
   PR is green?
5. Should `Native` keep its own variants in each family, or default to the
   stock Armada II variant where it has no rule of its own?
