# Playable races

Status: implemented in `sta_content::race::skirmish_races` (`crates/sta_content/src/race.rs`), used by the setup picker (`sta64/src/frontend/screens/data.rs`) and direct launch (`sta64/src/game/mod.rs`).

Instant Action uses the race ODFs referenced by the effective `races.odf`.
A resolved, nonnegative integer `instantActionSlot` makes that race eligible;
zero is a valid slot. Choices follow slot order. A unit's `race` string alone
does not make a faction playable, and start-unit availability does not decide
eligibility. Missing/invalid slot fields omit a modern race; malformed explicit
values produce a diagnostic. Standard layered includes and child-mod overrides
apply before these rules.
Canonical numeric `raceN` references are read in numeric order, within the
resolved `numberOfRaces` when present. Lowering that count in a child mod
excludes inherited trailing references. Without a count, the defined references
are used; the list is not truncated at 64. Malformed explicit counts are diagnosed.

The setup picker and the default direct launch use the same `skirmish_races` result.
A loaded catalogue remains authoritative even if empty, broken, or without any
playable entries. Only a bare database without `races.odf` retains the existing
unit-derived fallback for native/fake content. Launch is disabled without
eligible races; start-loadout validation remains a separate check. Campaign/NPC
race definitions remain loaded and available to their existing consumers.
Legacy profiles with a missing catalogue report it and offer no inferred races.

## Original Armada I

Measured in original Armada I 1.2 (#2459). The human and computer menus
use four controls in a fixed order. Each control selects a race by its
`name`. Its caption comes from the same key in the `multiplayer_setup`
section of `label.map`. The Random choice follows the named choices and
is initially selected in Instant Action. Two identical captions can select
different fleets. The game can select an original row even when that race
does not define `interfaceConfiguration`.

STA64 uses these controls on a mounted `Sta1Classic` profile with the
four matching race keys and setup captions, unless a module requirement
selects the A1Compat bridge. A translated caption stays local to each
client. Presets, Random, AI, launches and replays use race keys.
A missing label keeps the previous caption, a blank remains blank
and the first occurrence in the highest layer wins. See
`crates/sta_content/src/race/a1_sides.rs`.

A partial custom roster or a mount without side labels retains the
interface-based list. The complete list of eligible races remains available
for explicit launches and map assignments.

## A1Compat

The bridge follows the A2FOExtensions rule at
`7eaa2c76d3a7cd287a8f36940ad62c273cfabb76`.
`modules/A1Compat/race_menu_policy.cpp` supplies resolved race fields
to `rust/a2fo_core/src/config.rs::a2fo_rs_config_race`.
When the profile reads explicit slots, a valid table of distinct slots
in `0..numberOfRaces` takes precedence. Otherwise races defining
`interfaceConfiguration`, including inherited definitions, receive
consecutive slots in declaration order. A default path does not count
as a definition. Other Armada II profiles keep their slot policy.

The UI and skirmish APIs continue identifying factions by their existing unit
race keys. Multiple playable ODFs sharing one such key remain one setup choice,
as before; this change does not add a separate faction-variant identity format.
The earliest slot/stem choice supplies its start loadout and interface. Player
key lookup is separate from the existing general stem-first `Races::get`, so an
unrelated NPC ODF whose filename matches a playable key cannot replace it.
