# PR #NNNN: station grid cells follow footprintBuffer

Evidence grade: read from the executable, static (stock Armada II; the Fleet Operations
engines run the same routines, Roots changes only the box rotation before them).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| station grid layer (`footPrintBuffer`, `STATION_PLACEMENT_GRID_SIZE`) | Sta2Classic, Fo3, FleetOps4, Fo4 | a site's box grown by its `footPrintBuffer` was refused only when it overlapped another station's grown box | both boxes count in whole grid cells from the map's minimum corner (corners cut toward zero, clamped to the grid, both end cells included); a site is refused when they share a cell, so stations may be refused while still apart, and touching boxes are refused | the engine's placement grid converts both boxes to cells this way |
| inverted site box (negative `footPrintBuffer` larger than half the box) | Sta2Classic, Fo3, FleetOps4, Fo4 | never touched the grid | tests the cell both its corners fall in on each axis; none when they fall in different cells | the engine's cell loop runs from the first corner's cell to the second's |
