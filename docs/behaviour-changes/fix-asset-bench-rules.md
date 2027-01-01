# PR #NNNN: Measured picture rules: interface animation, letter advance, level files, world sprites

Evidence grade: measured (Armada II and Roots) and read from the executables, static; per row below.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `@anim` on buttons and panel pictures | All | Stood still | Play, looping: a step is the animation's length over its keys, in game time in the original games' content (real time in STA64's own mods), one phase for all | The originals animate every interface picture (measured in Armada II and Roots; read from the executables, static) |
| Letter advance of stock text | Sta2Classic (the Fleet Operations family's advances are whole already) | Each glyph's scaled width rounded up to a whole pixel | The scaled width as it is | Measured on Armada II |
| Levels below the last authored level file of a texture or height map | Sta2Classic, Fo3, FleetOps4, Fo4 | Generated | None: the last authored level stays | Measured in Armada II and Roots |
| Sprite node of a model under `default` | Sta2Classic, Fo3, FleetOps4, Fo4 | Cut out at half alpha | Solid, the picture's alpha ignored; a picture under `@skip` keeps its keyed pixels clear | Measured in Armada II and Roots; Fleet Operations 3 and 4 run the same draw (read, static) |
| Transporter and chant glow without its picture | Fo4 | Not drawn | A plain square in its colour | Measured in Roots (the transporter) |
