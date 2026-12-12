# PR #1869: Leg steering goes round a rotated station's box, not its bounding circle

Evidence grade: not measured (STA64's own steering rule; the original engines' steering round rotated station boxes is not established). The failing case was reproduced from a playtest capture on a rotation-enabled profile.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| leg test against a station box | profiles with station rotation (Fo4; Armada II profiles with the FO station-rotation option) | a leg counted as blocked when it came within the box's bounding circle plus the craft's radius and half the margin | blocked only when it crosses the box itself, grown by the craft's radius and half the margin (the box the route planner and separation use) | two long boxes with a wide gap can have overlapping bounding circles; a craft between them hit both circles every tick and looped for ever (#1865) |
| aim point round a station box | as above | a point on the bounding circle, advanced round it | the nearest corner of the grown box (plus a quarter margin) on the side opposite the box centre, then the best corner on the other side | the circle point lies far from the real box and can fall inside a neighbouring ring |
| craft inside the circle, outside the box | as above | counted as "inside" the obstacle, steered out and round | free; a craft closer to the box than the grown margin (resting against it) is tested against the box grown only to its own distance, so a leg away or along the face is free and one through the box is still blocked | the circle is not the obstacle |
| replay format | all | 32 | 33 | the content digest does not move; recordings of rotation-enabled games would desync |

Spheres (stock Armada II stations, planets, moons, fields) and the map-confinement checks are unchanged.
