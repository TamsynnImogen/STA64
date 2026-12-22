# Transport glow in the Armada II family, ghost team colour factor, race track lists (#1822, part of #1790)

## Needs your check

- [?] Transport glow (#1790): in stock Armada II, Fleet Operations 3.x, 4.0 and Roots under the Stock look, transport crew from a ship of one race to a ship of another: both ships should show the carrier's race's transport sprite for as long as it runs. Bench (#1772): size and placement against the original, and that the target shows the carrier's sprite, not its own.
- [?] Race music (#1790): Bench (#1772) an Evolution or Roots race with a music file and `track#` entries: the file plays, then the tracks.

## Follow-ups

- [ ] Transport glow: the Armada II family offsets the billboard by the unscaled bounding radius and scales only its size by the model's scale (read from the executable, static); STA64 uses the scaled radius for both (differs only for a unit whose scale is not 1). The sprite node's own colour is not applied (white in the shipped tables).
- [ ] Transport glow: the original clears the target's glow on a transport's end only when the target is a craft that is not dying; STA64 clears it in every case.
- [ ] `ghostTeamColorFactor`: applies to team groups of copies; copies of owned stations and ships come with the station-copy step (#1144). The original also draws copies at a global half intensity while it renders them (see the #1146 item on the copies' global intensity).
- [x] #1790 Armada I start modes and fleet lists, including `minimalUnits#` and the numbered start slots.
- [ ] #1790 Check Fo3 fleet-cap defaults (#1779), `lotsSupply` / `normalSupply` must-stop, the `cityTextureName` default, `normal*` / `lots*` absent defaults and the `fleetCapClass#` index cap.
