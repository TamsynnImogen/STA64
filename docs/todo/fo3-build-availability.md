# Dominion War build-button availability flags (PR #1820)

## Needs your check

- [?] Fleet Operations 3.x: select a yard whose build slots carry `buildItem#Availability` flags and compare which buttons show and which cells stay empty with the original, including a captured station of another race.

## Follow-ups

- [ ] Bench (#1772): does the original refresh an open build page at once when the fleet cap or an alliance changes, or only on the next button update? STA64 re-evaluates on every HUD refresh.
- [ ] Bench (#1772): the player's own team counts for `requiredAlliedRace`. (settled: Open: whether the player's own team counts as allied for `requiredAlliedRace` needs a running game; -)
- [ ] Bench (#1772): a rig whose turret slot follows the upgraded turret's slot loses the old turret's button once the upgrade's tech is available, in play.
- [ ] `requiredAlliedRace` and `buildableByOwnerRaceOnly` as build gates (build start, hotkey, greyed button) stay with #1818, which can reuse `build_availability::required_ally_present` and `sta_sim::tech::required_ally_in_view`.
- [ ] `requiredAlliedRace` in matches that are not to the death: the original counts an eliminated ally there; the world view has no match-type field (only per-mode state such as the Collect Latinum or Assault objective), so STA64 leaves eliminated players out in every match type (interim).
- [ ] `requiredAlliedRace` naming the race the engine numbers first: the hook treats race number 0 as "no requirement"; not modelled. The original also matches the race name case-sensitively and crashes at load on a name that is no race; STA64 ignores case and gives no load warning.
- [x] An item in two slots, one hidden and one shown: the original's palette hotkey takes the last matching slot's result; STA64's hotkey follows the shown button. (accepted: Hotkey with item in two slots edge case)
- [ ] Fleet Operations 3.x `buildyard` class (module yards): the original's yard page does not consult these keys, but STA64 filters it like any other producer (`availability_filter` in `crates/sta64/src/ui/hud/model.rs`, reached by the module page's Build button). Skip the class there.
- [ ] Research stations: the availability tests use the item a slot names at load, not the current pod tier's item.
- [ ] The HUD's other build-page tests (greyed state, requirement texts) still use the building's own race, not the owning seat's; check captured stations against the original.
- [ ] `BuildDef::flagged_slots_of` infers which unlisted items players may build in XML trees from the presence of `buildItem#Availability`, also in the Fleet Operations 4.0 and Roots profiles whose engines do not read the key: an inference from data, not an engine rule. Open question for Cedric.
