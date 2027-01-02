# PR #3037: Doubled node names, bump map level files, `@skip` in the world, a sky's additive parts, saved copies

Evidence grade: read from the executable, static (Armada I and Armada II; the Fleet Operations hooks read for the texture loader and the `@skip` colour). The saved copy is STA64's own record.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A model with two nodes of one name: which is the attachment point (weapon, build, dock, repair, research pod, aim and gate points) | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | The first in the file | The last in the file, for the rules and for what is drawn at the point. Native keeps the first. Installed files have such pairs: their weapons fire from the other point, and a replay recorded with them no longer matches | The games search a model's nodes newest first |
| A model with two nodes named `damage`, `crew`, `borg`, `lights` (or `light`) or after a system | all | The first in the file is the one a craft's state switches | The last | `lights` and `damage` are found like the attachment points; for the others see docs/DIFFERENCES.md |
| Level files of a TGA height map (`<name>_1`, `<name>_2`, ...; Armada I's spelling in its profile) | all | Not read: every smaller level of the relief was made from the base | Read like a colour texture's, each turned into a normal map on its own; the levels below the last file are made from it | The Armada II family converts each level file of a bump map |
| An additive part of a model that is drawn unlit (a sky, an effect's field model) | all | Dimmed by the alpha of its picture | Adds the picture's whole colour | The blend is one and one; the alpha takes no part |
| `@skip` on the picture of a sprite drawn in the world (on a model, a particle, a star, a shot) | Sta1Classic | Ignored | The texels of that colour are clear | The colour is stored with the texture and used by the game's texture code |
| The same, where the picture is a DDS | FleetOps4, Fo4 | Ignored | The opaque texels of that colour are clear and black | The hooks hand the colour to their DDS loader |
| A last-seen copy of a captured station after a save is loaded | all but Native | Drawn by the race of its class until the station is seen again | Drawn with the assimilated look it had when the save was made | The originals save their copies as they were |
