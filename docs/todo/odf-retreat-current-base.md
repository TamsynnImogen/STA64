# Computer craft retreat to the current base

## Follow-ups

- [ ] The shield points recorded when an effect takes the generator down (`repair/downed_shields.rs`) are read on the tick after the effect landed, and only for a computer seat's craft: a craft that changes to a computer seat while the effect runs is recorded then. `GetRealShieldPercent` (Armada II) should answer that record while the generator is off (read from the executable, static); it answers the live shields.
