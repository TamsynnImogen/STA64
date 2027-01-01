# PR #3040: Billboards keep their size, missing pictures, tiled beams, bars over ships, rank marks

Evidence grade: read from the executable, static (Armada I and Armada II; the rank marks' hooks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A camera-facing sprite on a SOD model, on or below a node with a size (a size track), or on an unevenly scaled unit | all | Scaled by every size above it | Its table size times the unit's own scale (the one across the unit, for both sides); only its place follows the model | The games size a sprite from its table and take only its place from the model |
| A shot, fireball sprite, shockwave ring, warp flash or star whose picture is in no mounted file | all | Not drawn | Drawn in its plain colour | The games bind no picture, which reads white |
| A beam sprite with `@tile_u` whose rectangle is narrower than its picture | Sta2Classic, Fo3, FleetOps4, Fo4 | Each repeat showed the rectangle | Each repeat shows the whole picture from the rectangle's left edge | As the original tiles it |
| A bar over a ship whose sprite has `@snap_to_pixel`, on a window whose logical pixels are not whole ones | Sta2Classic, Fo3, FleetOps4, Fo4 | Left and top edge between two pixels | On a whole pixel, size unchanged | As the original places it |
| A rank mark whose sprite names an animation | Fo3, FleetOps4, Fo4 | Stood on its first picture | Plays | The games play every sprite's animation |
