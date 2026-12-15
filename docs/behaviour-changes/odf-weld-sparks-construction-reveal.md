# PR #NNNN: welding sparks and construction reveal follow each game

Evidence grade for every row: read from the executable, static (all five games; the Fleet Operations and Roots
engines run the same routines). The spark radius row is also measured (a bench readout of two objects).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| construction reveal without `constructionChunks` | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | STA64's spatial chunks (a built-in count) along the model's longest axis, started at the first worker-bee weld | the first n faces in the engine's draw order, nothing for a fixed delay, then n growing with the build time; the bee weld no longer gates it | the originals reveal by a face limit; no game reads `constructionChunks` (#1960, #1763) |
| `constructionChunks` | every profile | the chunk count (a built-in default when absent) | set: STA64's chunk reveal as before (a mod's opt-in); absent: the face-limit reveal (Native keeps the chunks by default) | as above |
| build spark edges | every profile but Native | one spark per edge of the new chunk frontier | each newly revealed face's three edges, each edge of a mesh once, from the lower-index vertex to the higher | the original's weld edge routine |
| `weldingAnimSpeed` | every profile | ignored for drawing; build sparks shared the sprite's flipbook on the game clock | each spark's flipbook runs on its own clock from its birth at this speed (class default when absent) | the original advances each spark's animation by it (#1953) |
| hull-hit, death and repair spark size | Sta2Classic, Fo3, FleetOps4, Fo4, Native | sized by the selection radius (half the model box's diagonal) | sized by the bounding sphere: the padded shield ellipsoid's largest semi-axis, `shieldPad` included | the original's bounding sphere is that radius (#1981, #1041) |
| starfield index limit without `cfgSTARFIELD_NUM_*` | Sta2Classic, Fo3, FleetOps4, Fo4, Native | another layer's limit, else a large STA64 value | the engine's own built-in limit for that layer | the engine's globals keep their initial values (#1740) |
