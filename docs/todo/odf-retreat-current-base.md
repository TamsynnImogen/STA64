# Computer craft retreat to the current base

## Follow-ups

- [ ] `GetRealShieldPercent` (Armada II) should answer the shield points on record while the generator is off (`repair/downed_shields.rs`; read from the executable, static); it answers the live shields.
- [x] Under the Fleet Operations hooks a damaged computer craft parked beside an occupied base site searches for an open spot on every tick (`repair/retreat.rs`, `fallback_spot`). Idea: let idle craft search once a second, staggered by id. (done: each craft searches at most once a second, wherever it is, and not once it has parked)
- [x] A mission's own computer sides (idle seats) do not retreat in STA64, only a computer player's seat or one whose AI flag a script wrote: the original tests the flag, which every computer start location sets (read from the executables, static). Done: they retreat while attacking; idle craft stay put in missions as before.
- [ ] On a map that names a script, a seat set to Idle or played by an agent counts as one of the mission's computer sides (`Sim::a2_computer_seat`), so its attacking craft retreat, as they already pursue at red alert. Tell such seats apart if one is ever used in a mission.
