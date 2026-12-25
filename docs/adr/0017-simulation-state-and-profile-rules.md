# ADR 0017: Rules per game in one place per subject

- **Status:** accepted
- **Date:** 2026-12-17, cut to its rules half and accepted 2026-12-24; R10
  amended after the client split (packages for the client; accepted by merging)
- **Deciders:** Cedric (2026-12-24); accepted with the merge of #2637.
- **Relates to:** [ADR 0002](0002-deterministic-simulation.md) (digests);
  [ADR 0004](0004-modding-v1.md) D2, D5, D9, D10, D11;
  [ADR 0006](0006-fo-profile-detection-order.md);
  [ADR 0010](0010-save-and-load.md) V1;
  [ADR 0011](0011-group-movement.md) G12 (`GroupRules::defaults(profile)`);
  [ADR 0016](0016-split-the-sta64-crate.md) (the client's crates); WORKPLAN
  TOOL-29, SIM-84 to SIM-88, UI-58 to UI-61 and RND-39 to RND-41

The first version was called "Simulation state in owned parts, profile rules
resolved once, crate split deferred". The file keeps that name so that links to
it stay valid. Its other half, the state of a match in owned parts, is taken
out (see "Not decided here").

## Context

STA64 plays six rule sets, the `Profile` variants: `Native`, `Sta1Classic`
(Armada I), `Sta2Classic` (stock Armada II), `Fo3`, `FleetOps4`, and `Fo4`
(Roots). Where the games differ, the code asks which game it is, on the spot.
Counted on 2026-12-24 (`5dffdd08e`, production code only, by a script that reads
text and is good to a few percent):

| Where | Lines that name a game or a game family | Files |
|---|---|---|
| `sta_sim` | 491 | 112 |
| `sta_content` | 447 | 31 |
| `sta64` | 333 | 103 |
| `sta_ai` | 30 | 9 |
| `sta_mission` | 23 | 17 |
| `sta_bench` | 1 | 1 |
| **All** | **1,325** | **273** |

On 2026-12-17 it was about 1,000, on 2026-12-01 about 220. Every measured
difference between the games became one more test where it was needed.

The code at each spot is mostly readable: many tests sit in small, named,
commented functions, and long `if … else if …` ladders over games are rare.
What is missing is a place where the answers meet:

- Nobody can list how two games differ in one subject without reading all of it.
- Two places can answer the same question differently. The rule for docking at
  an ally's repair yard is written in `repair/service.rs` and again in
  `context.rs`, and the two do not agree for stock Armada II.
- `is_armada2()` and `has_fo_hook()` answer "no" for a game nobody thought of,
  and a `match` with `_ =>` silently hands it another game's rule. The compiler
  points out only a few dozen of all these places when a profile is added.

The better shape is in the code already: `GroupRules` and `ConfinementRules` in
`sta_content` are structs of values per game; `GroupRules::resolved` lays the
mod's header over the defaults; `build_item_limit` is one `match` that names
all six games.

**Is it easy to reverse?** Each PR is, and no save, replay, protocol, content
or mod format changes. It still needs a record: every later change to a rule is
written against this shape, and CI refuses the old one.

## Decision

Decision ids keep the numbers of the first version. R1 to R3 and R11 are taken
out and not reused.

**R4. One small rules struct per subject, beside its subject.** `RepairRules`,
`ReplacementRules`, `SpecialRules` and so on, each in a `rules.rs` next to the
code that uses it, in the simulation, the computer player, missions or the
client. The struct is built in **one full `match` over the games**: every
`Profile` variant is named, with no `_ =>` and no guard arm. The rest of the
code asks the rule, not the game.

```rust
// repair/rules.rs (sketch)
impl RepairRules {
    pub fn of(profile: Profile) -> &'static RepairRules {
        match profile {
            Sta1Classic => &ARMADA_1,
            Sta2Classic => &ARMADA_2,
            Fo3 | FleetOps4 => &FLEET_OPS,
            Fo4 => &ROOTS,
            Native => &NATIVE,
        }
    }
}
```

A game that shares most rules with another is written as the difference
(`..FLEET_OPS`). A new profile is one line per subject, and the compiler lists
every subject that still lacks it. There is no table of all rules and no trait
per game.

A rule lives in `sta_content` only when the content layer itself or a mod key
needs it, because every change there rebuilds everything.

**R5. A rule is named for the behaviour.** Where games differ in kind, the
value is an enum whose variants say what happens (`OwnOnly`,
`ConfirmedAllies`), each with its evidence grade. A game's name appears in a
variant only where the behaviour has no shorter description. Numbers are
`Fixed` or integers; a bool only for a true on/off rule. Values that change
together because one engine does them together are one enum, not several bools
that must agree.

**R6. Mod keys lie on top.** Order: the game's default, then what the mod chain
declares for the whole database (`Features`, the `RTS_CFG.h` rules, the files
D9 reads), then a unit's own key. Where such a key exists, the content layer
lays it over the default, as `GroupRules` does. Nothing changes for mods: no
new file, key or format, and no code patches (D2). Opening a rule to mods later
is a typed D9 key with a D10 digest entry, in its own PR.

**R7. Rules are neither hashed nor saved; their inputs are.** They follow from
the profile and the content, and both are in the content hash already
(`content:profile`, `content:features`, the header rules). After a load they
are worked out again. An input that is not yet a digest entry becomes one (D10)
in the PR that adds it. That PR changes content hashes and is a behaviour PR,
not part of this conversion.

**R8. CI refuses new scattered tests.** A check counts, per crate, the
production lines that name a game or ask `is_armada2()` or `has_fo_hook()`, on
the pull request and on its merge base. It fails when a crate has more than
before, and names the lines. All `sta64*` crates count as one, and code that
moves between crates is not new, so ADR 0016's moves change nothing. No number
is committed, so no shared file is edited.

- **Free:** `rules.rs` files, the patterns of a full match over the games, test
  code, and the ODF and config loader files of `sta_content`, which the script
  lists by name: they read or ignore a key per game and are the right place for
  such a test. The rest of `sta_content` is counted.
- **Exception:** a check that has to stay where it is, for example one for
  reading an old snapshot, gets a comment with its reason on the line or directly
  above (`// profile-guard: allow, <reason>`). It then does not count, and the
  check lists it on the pull request, where reviewers judge the reason.
- The two family functions and `Profile::ALL` become compiler-checked, so that
  a new profile must be decided there too; this follows in a second PR. The
  groups that are spelled out by hand today get names.
- Zero is not the goal. A test in a small named function may stay until its
  subject is converted.

**R9. `sta_sim` stays one crate.** Its modules import each other in a large
cycle, its `impl Sim` blocks must live in `Sim`'s crate, and building its tests
after a change takes about 1½ minutes. A split needs its own ADR and a measured
gain.

**R10. The big simulation subjects are converted now, the rest when other work
opens the files.** First the guard (TOOL-29), then the pilot, repair (SIM-84),
which sets the pattern. Then replacement and start effects, specials and cloak,
combat, economy and production (SIM-85 to SIM-88), one subject per PR. In the
client, the HUD's commands (UI-58 to UI-61) and the shield, cloak and shot
effects (RND-39 to RND-41) follow, now that ADR 0016's split has moved their
crates. Orders, movement, spawning, snapshots, the computer player, missions and
the rest of the client have no packages of their own: work that opens such a
file for another reason converts the subject it touches, in a PR of its own
before or after. Stopping after any subject is fine: a finished one is finished,
and the guard keeps the rest from growing.

*Not converted:* the loaders in `sta_content`; file and folder names per game;
restoring old snapshots and hashes; a rule used once and already in a full
`match`; tests that compare with an original game.

**R12. A conversion changes no digest.** Its PR shows: every digest pinned in
the tests unchanged; the replay fixtures in `crates/sta_sim/tests/fixtures`
giving their recorded digests; snapshots equal to `main`'s except the
fingerprint; `sta-bench golden --against` with goldens recorded on `main`
passing for every game whose install the author has (stated without values; the
goldens stay outside the repository). Each subject gets a short test that goes
over `Profile::ALL` and states what each game gets, equal to the old answers,
and one test per rule value that involves no game. A conversion never changes
behaviour. Where two places disagree today, the rules struct first keeps both
answers, and the fix is a PR of its own.

## Not decided here

**The state of a match in owned parts** (R1 to R3 of the first version, and the
freezes of R11). The simulation keeps its one `Sim` struct. Splitting it means
about eight PRs with freezes on the busiest files, and the rules do not need it.
It can be proposed later as a decision of its own, in a new ADR.

## Alternatives considered

- **Leave it.** The count grew by about a third in one week, and each new
  rule adds places to find.
- **One value with all rules, resolved at match start** (this ADR's first
  version). A single struct every subject edits is a file everyone queues for,
  and in `sta_content` it rebuilds everything.
- **One trait per game.** The games share rules in families (Roots runs the
  Armada II code with changes), mods choose per rule, and a trait per game
  invites whole-game copies.
- **Only bools, by extending `Features`.** Cannot say three behaviours, and
  switches that must agree drift apart. `Features` stays the switch surface
  that ODF keys set per unit.
- **Hash or save the rules.** They follow from inputs that are hashed and saved
  already; storing them adds a record and a second truth.
- **Convert everything in one go.** About twelve PRs. The rest gains little
  before somebody needs to change it.

## Consequences

- How the games differ in one subject can be read in one file, and each rule
  can be tested without naming a game.
- Players and modders notice nothing. Later a rule can be opened to mods in one
  place.
- It does not make builds faster, does not shorten long functions, and does not
  say whether a rule is right.
- Subjects not yet converted keep the old shape, perhaps for a long time. The
  code has both until then.
- A PR that must tell games apart in an unconverted subject writes a full
  `match`, starts that subject's `rules.rs`, or gives its reason in an exception
  comment that reviewers see (R8).
- `docs/ARCHITECTURE.md` ("Content profiles") gets a paragraph on rules files
  with SIM-84. No handbook change.
- `Native` is named in every full `match` like the other games. Where it has no
  rule of its own, it points at the stock Armada II values, and that is visible.

## Open questions

None.
