# PR #2738: A ship that stations wall in flies out over them

Evidence grade: read from the executable, static (stock Armada II; the Fleet Operations and Roots hooks leave the
routine alone, the packed 3.x executable was not read); measured on one flight for Armada I. Native follows by STA64's own choice.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a ship in a pocket between stations from which the planner finds no way out on the ground | all | stayed there for ever; its orders ended after a while, and a computer player gave the same order again and again | flies out over the stations, or under them when it is lower than they are | the originals push a ship off a station upwards or downwards as well as sideways, so no pocket holds it |
| a ship pushed into a gap between stations narrower than itself | all | hung there at full thrust, pushed back from both sides | flies out over the stations; free space right beside the gap does not count as a way out. A ship that only touches stations leaves on the ground | as above |
| a ship that only the building footprints of stations shut in (in the footprint of the yard that built it, or between footprints with room between the stations) | all | flew straight at its goal, or stopped at the edge of the pocket | plans round the stations themselves and leaves on the ground, also through a gap narrower than a planner cell (the narrow-way search of #2691); it never flies over them | the footprint is the planner's margin, not a body |
| a ship outside a closed ring of stations, with its goal inside | all | flies to the nearest place it can reach | unchanged (the originals let it in: open difference, [DIFFERENCES.md](../DIFFERENCES.md)) | walls of stations: a separate decision |
| planets, asteroid fields and the map edge | all | hold a ship | unchanged | only stations are flown over |
