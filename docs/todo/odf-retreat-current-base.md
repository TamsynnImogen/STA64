# Computer craft retreat to the current base

## Follow-ups

- [ ] The shield points recorded when an effect takes the generator down (`repair/downed_shields.rs`) are read on the tick after the effect landed, and only for a computer seat's craft: a craft that changes to a computer seat while the effect runs is recorded then. `GetRealShieldPercent` (Armada II) should answer that record while the generator is off (read from the executable, static); it answers the live shields.
- [x] Under the Fleet Operations hooks a damaged computer craft parked beside an occupied base site searches for an open spot on every tick (`repair/retreat.rs`, `fallback_spot`). Idea: let idle craft search once a second, staggered by id. (done: each craft searches at most once a second, wherever it is, and not once it has parked)
- [x] A mission's own computer sides (idle seats) do not retreat in STA64, only a computer player's seat or one whose AI flag a script wrote: the original tests the flag, which every computer start location sets (read from the executables, static). Done: they retreat while attacking; idle craft stay put in missions as before.
- [ ] On a map that names a script, a seat set to Idle or played by an agent counts as one of the mission's computer sides (`Sim::a2_computer_seat`), so its attacking craft retreat, as they already pursue at red alert. Tell such seats apart if one is ever used in a mission.
