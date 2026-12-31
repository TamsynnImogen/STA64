# What missions set on a craft (combat/mission-protection)

- [ ] Armada I, not established: how far the hull of a craft that cannot die may fall, whether a script's system damage and timed effects spare its engines (`combat/rules.rs`), whether `CraftCanRepair` and `ButItCanBeDerelicted` reach stations (`switches.rs`), and whether a script's crew write reaches a planet without crew (`colony::scripts_crew_planets`). All keep STA64's earlier rule.
- [ ] Armada II family: script orders do nothing on a ship without the special-forces flag. The engine's test asks for a craft, so it should refuse a station without the flag too; `sta_mission`'s order gate asks ships only. Changing it can stop station orders of missions that never set the flag: check the converted missions first.
- [ ] Armada II family: a hit on a craft that cannot die whose hull is already below a tenth of the maximum lifts it to that tenth in the engine; STA64 leaves it where it is.
- [ ] Fleet Operations and Roots: whether a script's race write reaches a planet as in Armada II is not established; STA64 does it in Armada II only (`attrs.rs`, `edit_unit_race`).
