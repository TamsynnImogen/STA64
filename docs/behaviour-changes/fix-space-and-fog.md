# PR #0: Space, planets, fog and moons follow the originals

Evidence grade: read from the executable, static (the Fleet Operations grid colour: read from the hooks, static).
Nothing here is measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| resource moon (`classLabel = scrap`) while it is mined | Sta2Classic, Fo3, FleetOps4, Fo4 | full size and full glow until it is gone | drawn down to half its size, and its glow shell darker, by the share that is left; a script's scale does not apply to it | the engine sets both from the share every update |
| large nebulae, asteroid fields and planets in the fog | Sta1Classic | in sight by any part of their circle | in sight by their middle | that game asks the middle of every object |
| `cfgSTRATEGIC_GRID_RENDER`, `cfgTACTICAL_GRID_RENDER` missing | all but Native | no map grid | the map grid shows | the mode stays at its zero start, the grid (Armada I: its one grid switch starts shown) |
| `cfgSTRATEGIC_GRID_RENDER`, `cfgTACTICAL_GRID_RENDER` present; the grid key | Sta1Classic | the entries set each view's mode; the key steps through grid, bars, none | the entries are ignored and the grid starts shown; the key shows or hides it in every view | that game has one switch and reads no entry for it |
| colour of the map grid | Fo3, FleetOps4, Fo4 | stock Armada II's yellow | dark blue | the hooks set their own colour |
| mission call `GridVisible` | Sta1Classic | no effect | shows or hides the map grid | the call sets the flag the grid is drawn by |
| a detail-row entry of `ART_CFG.h` the file lacks (`DETAIL_<n>_STARFIELD_*`) | Sta2Classic, Fo3, FleetOps4, Fo4 | taken from a near row or STA64's own values; no count limit | minus one: no stars without the count entries or without a distance | the config reader's answer for a missing key |
| star size below zero | all | no star | a star of the absolute size | the quad's corners only swap |
| star layer with a distance below zero | all | all its stars at the map's centre | no stars | the engine could never place one |
| `DETAIL_<n>_STARFIELD_*` row | Sta1Classic | always the middle row | the row of the `graphics_detail` setting | the engine reads the current detail level's row |
| `STARFIELD_*_STAR_NUM_REPRESENTATIONS` | Sta1Classic | ignored, every star the `.0` sprite | each star one of that many sprites, at random | as the engine picks them |
| tumble and pulse of nebulae while a mission script pauses the game | all | went on | stand still | the engine runs no game cycle then |
| first frame of a new ion storm | Sta2Classic, Fo3, FleetOps4, Fo4 | its parts in the model file's pose | already turned | one-frame flicker removed |
