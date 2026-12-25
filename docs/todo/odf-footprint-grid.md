# Station grid cells follow footprintBuffer (#2388)

## Needs your check

- [?] [A2 FO Roots] Station grid cells (#1951, #1772): place a station with a positive `footPrintBuffer` and try a second one beside it at growing distances, in stock Armada II and in Roots. The second is refused until its widened box starts in the next grid cell past the first one's widened box, counted from the map's corner, and a box that ends exactly on a cell line also takes the cell past it. Compare the refused distances with STA64 on the same map (STA64 works in fixed point, the original in single floats; a box edge within a hair of a cell line may round the other way).

## Follow-ups

- [ ] [A2 FO Roots] Removing a station from the station grid: the engine clears every cell of the removed box, including cells a neighbouring station or a nebula also blocks, so a neighbour may lose cells until the map reloads. Who calls the clearing routine on removal is not read; STA64 rebuilds the grid from the standing stations on every test. Read the removal path; if it clears shared cells, keep a grid in the sim state and reproduce it (bug-compatible).
- [ ] [A2 FO Roots] The placement ghost's cell overlay is centred on the ghost; it does not show the station grid's cells, which run from the map's corner (`crates/sta64_ui/src/ui/hud/ghost.rs`).
- [ ] [A2 FO Roots] Orbital sites (a planet's orbit) keep exact rectangles in STA64's grid layer; the engine's orbital placement test does not consult the station grid at all.
