# PR #1820: Dominion War hides build buttons by their availability flags

Evidence grade for every row: read from the executable, static (the Dominion War hook, the engine
routines it patches, and the Fleet Operations 4.0 and Roots binaries for the absence of a reader).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buildItem#Availability`, `buildItem#AvailabilityParent` | Fo3, Native | not read: every listed item had a button, greyed while its tech or fleet cap was not met | a slot whose flags do not hold has no button; its cell stays empty, the other buttons keep their places, its palette hotkey does nothing; building, the AI and queues are unchanged | the Dominion War hook filters the build buttons and the palette hotkey by these keys |
| race in the availability tests | Fo3, Native | (no such test) | the owning seat's race, not the building's own (a captured building tests its new owner) | the hook asks the owning team's race |
| `requiredAlliedRace` | Fo3, Native | not read | read; used by the availability flags only (a confirmed ally of that race, the owner's own seat included, alive) | the hook's allied-race test |
| `buildItem#Availability`, `buildItem#AvailabilityParent` | FleetOps4, Fo4, Sta1Classic, Sta2Classic | not read | still not read (data that sets them is ignored) | no reader in those engines |
