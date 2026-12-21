# Computer player plan model and strategic config, Armada II family (PR #2451)

## Follow-ups

- [ ] The miners kept, home defence and wave sizes still read `min_resource_force`, `min_defense_force`, `min_attack_force` and `max_attack_force` from the loaded files alone with STA64's defaults, not from the plan model; the original planner uses those keys as goal force floors (and never reads the wave ceiling). Replace with the goal planner (#2050, strategic planner parts 3 to 5).
- [ ] The plan model is built but only the scout odds and resource tendencies read it; the strategic map, goals, scheduler and fleets that read the rest are still to come (#2050).
- [ ] A whole-number plan key written with a fraction counts as absent, and one beyond 32 bits saturates (STA64's rules; how the engines' parser treats either was not read).
- [ ] The freighter node choice still treats an absent spread coefficient as 0; the engine's parser gives -1, which spreads nothing as well, so nothing differs, but the code comment's interim note can go when the strategic map lands (`sta_sim` economy/node_choice.rs).
- [ ] What a plan file of zero bytes does in the engines (some Fleet Operations and Roots installs blank stock files that way) was not read; STA64 loads it as a file that defines nothing.
- [ ] Skirmish seats still go from the base plan straight to the race's Instant Action plan: the setup load of the exploration personality between them, and the later posture switches, belong to the plan-switching part (#2050, strategic planner part 5; rule in compat-fixed-name-and-per-format-files.md). Until then a key that personality defines (scout odds, resource tendencies) keeps the base plan's value, so the "after" column of this PR's behaviour-change rows is interim for skirmish.
- [?] The config entry files for the strategic map settings (docs/data/cfg) name the config file in `file =` and in their notes, as the folder's format and the earlier entries on main do; the plan-model brief wanted that file name in code only. Decide whether the folder convention (and the 2026-12-14 ruling that docs may name install files) covers it, or whether the entries should drop the name.
