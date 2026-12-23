# PR #NNNN: Race colours: a rig's station takes its race when the build starts, exact-case race lookups

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Race of a station a construction rig builds | all | The rig's race, copied when the station completes; a re-race of the rig during the build reached the station | The rig's race, copied when the rig starts the build; a later re-race of the rig does not reach it. In a scripted mission the unfinished station is drawn in the rig's race colour | The original copies the race at the build start |
| Mission race colour of a unit whose `race` matches a race `name` only when letter case is ignored (`empty`, `borg`, `dominion`, `federation`, `klingon`, `romulan`) | Sta2Classic, Fo3, FleetOps4, Fo4 | The colour of the race it matched ignoring case | Its team colour: such a value finds no race. Two races whose names differ only in case each keep their own table entry | The originals compare a unit's `race` with the race files' `name` letter case and all |
| Crew status colour tiers (`crewYellowStatus`, `crewRedStatus`) of a unit | all | The race file whose stem equals the unit's `race` first, then a race of that name in any case | The first race whose `name` equals the unit's `race` exactly; none (default tiers) otherwise | A unit finds its race by name, as the originals look it up |
