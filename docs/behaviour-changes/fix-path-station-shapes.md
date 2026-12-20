# PR #2369: Collision: stations push ships off their shield ellipsoid

Evidence grade: read from the executable, static, for stock Armada II (collision prevention measures the overlap of shield ellipsoids along the line between the centres; a station never moves; the ellipsoid is centred on the hull box centre and padded by `shieldPad`). Roots: the same routines, byte-identical (read from the executable, static). Fleet Operations 3.x and 4: assumed to match, derived from data (their engine is packed). The station-rotation module turns the placed station, its footprints and its planner rectangles; it does not change collision (read from the module's source, static). Craft against station is not measured on the bench.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Station collision shape | Sta2Classic, Fo3; FleetOps4 without the station-rotation module | A circle of three quarters of the model circle, round the model origin | The shield ellipsoid's outline (semi-axes along the model's x and z, centred on the hull box centre, turned with the station) grown by the craft's body; pushed out along the line from its centre | The original collides with the shield ellipsoid |
| Station collision shape | Fo4 (Roots), and any Armada II family content with the station-rotation module | The rotated footprint box (model box and side buffers) | The same shield outline, turned with the station | The module rotates placement and planning only; collision stays the ellipsoid |
| Steering round a station | Sta2Classic, Fo3, FleetOps4, Fo4 | Round the circle or the footprint box above | Round the shield outline itself | Steering keeps clear of what collision blocks |
| Fast-step stop at a station, confined-craft contacts | Sta2Classic, Fo3, FleetOps4, Fo4 | Against the circle or box | Against the shield outline | Same shape on every collision path |
| Shield ellipsoid loading | Fo3, FleetOps4, Fo4 | Not read | Read from the SOD as for stock Armada II (content digest includes it in the current era) | Collision needs it; shots and mines in these profiles keep their previous rule |
| Station collision | Sta1Classic, Native | Circle round the model origin | Unchanged | Out of scope; Armada I keeps its own rule |
