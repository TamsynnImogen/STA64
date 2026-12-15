# Dominion War build-button availability flags (PR #1820)

## Needs your check

- [?] Fleet Operations 3.x: select a yard whose build slots carry `buildItem#Availability` flags and compare which buttons show and which cells stay empty with the original, including a captured station of another race.

## Follow-ups

- [ ] Bench (#1772): does the original refresh an open build page at once when the fleet cap or an alliance changes, or only on the next button update? STA64 re-evaluates on every HUD refresh.
- [ ] Bench (#1772): the player's own team counts for `requiredAlliedRace`.
- [ ] Bench (#1772): a rig whose turret slot follows the upgraded turret's slot loses the old turret's button once the upgrade's tech is available, in play.
- [x] `requiredAlliedRace` and `buildableByOwnerRaceOnly` as build gates (build start, hotkey, greyed button): done on main (#1818, `sta_sim::tech::build_races_in_view` and `required_ally_in_view`). (checked: Fo3: owner-race and allied-race gates on buttons, hotkeys and build start. Other profiles: keys not read. A1: paused)
- [x] `requiredAlliedRace` in matches that are not to the death: done on main: an eliminated ally still counts while an alternative objective is active (`sta_sim::tech::build_requires_living_ally`). (checked: Fo3: eliminated allies count unless the match is to the death. Other profiles: key not read. A1: paused)
- [ ] `requiredAlliedRace` naming the race the engine numbers first: the hook treats race number 0 as "no requirement"; not modelled. The original also matches the race name case-sensitively and crashes at load on a name that is no race; STA64 ignores case and gives no load warning.
- [x] An item in two slots, one hidden and one shown: the original's palette hotkey takes the last matching slot's result; STA64's hotkey follows the shown button. (accepted: Hotkey with item in two slots edge case)
- [ ] Fleet Operations 3.x `buildyard` class (module yards): the original's yard page never applies the availability keys, so skip the class in `availability_filter` (`crates/sta64/src/ui/hud/model.rs`). (build-ready: Fo3: buildyard pages ignore buildItem#Availability. Other profiles: keys not read. A1: paused)
- [x] Research stations: the original also tests the item the slot names at load (the class's slot list), then redraws each slot for the current pod tier; no Fo3 research station sets the keys, so keep STA64's load-time item and tick the item. (checked: Fo3: availability test uses the load-time slot item; research-tier redraw follows; dormant in Fo3 data. Other profiles: keys not read. A1: paused)
- [ ] The HUD's other build-page tests (greyed state, requirement texts) still use the building's own race, not the owning seat's; check captured stations against the original.
- [ ] `BuildDef::flagged_slots_of` infers which unlisted items players may build in XML trees from the presence of `buildItem#Availability`, also in the Fleet Operations 4.0 and Roots profiles whose engines do not read the key: an inference from data, not an engine rule. Open question for Cedric.
