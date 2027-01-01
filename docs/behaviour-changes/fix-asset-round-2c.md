# PR #3040: Billboards keep their size, missing pictures, tiled beams, bars over ships, rank marks

Evidence grade: read from the executable, static (Armada I and Armada II; the rank marks' hooks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A camera-facing sprite on a SOD model, on or below a node with a size (a size track), or on an unevenly scaled unit | all | Scaled by every size above it | Its table size times the unit's own scale (the one across the unit, for both sides); only its place follows the model | The games size a sprite from its table and take only its place from the model |
| A shot, fireball sprite or warp flash whose picture is in no mounted file | all | Not drawn | Drawn in its plain colour | The games bind no picture, which reads white |
| A shockwave ring or star without its picture | Sta2Classic, Fo3, FleetOps4, Fo4 | Not drawn | Drawn in its plain colour | The same |
| The transporter or chant glow without its picture | Sta2Classic | Not drawn | A plain square in its colour | The same |
| A beam, streak or square with `@tile_u` | Sta2Classic, Fo3, FleetOps4, Fo4 | Beams repeated the rectangle; streaks and squares showed it once | The whole picture, from the rectangle's left edge, once per rectangle width of the drawn edge | As the original tiles it |
| A bar over a ship whose sprite has `@snap_to_pixel` | Sta2Classic, Fo3, FleetOps4, Fo4 | Left and top edge where the layout put them | On the whole pixel the original starts on (one after the floored edge, so one further right and down on an unscaled window), size unchanged | As the original places it |
| A rank mark whose sprite names an animation | Fo3, FleetOps4, Fo4 | Stood on its first picture | Plays | The games play every sprite's animation |
