# PR #2316: ODF: station buffers, special-weapon autonomy flag and crew cost per game

Evidence grade for every row: read from the executables and the Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `crewCost` as a build cost | Sta2Classic, Fo3, FleetOps4, Fo4 | a build took no team crew | a build starts only when the team crew is at least the built class's `crewCost` and takes it then (on queueing for a yard that charges then); a team below zero crew starts nothing | every engine's build start (and the hooks' replacement of it) tests and charges the crew with the other costs |
| build refund | Sta2Classic, Fo3, FleetOps4, Fo4 | crew untouched | the crew comes back through the team crew add: clamped to the crew capacity, nothing while the team is above it | the cancel gives every cost back through the team's add routines |
| negative replace-weapon `CrewCost` | Fo3, FleetOps4, Fo4 | crew added with no cap | crew added through the team crew add, kept to the crew capacity | the hooks call the team's crew add |
| reload crew factor | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | any unit with a crew maximum below its crew status thresholds | only a class whose `crewCost` is not 0 | the reload routine skips a class without a crew cost |
| negative `footprintBuffer` | Sta2Classic, Fo3, FleetOps4, Fo4 | clamped to 0 | used as written: the map-edge and station-grid box shrinks | the placement test grows the box by the value as read |
