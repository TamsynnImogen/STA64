# Station grid cells follow footprintBuffer (#2388)

## Follow-ups

- [ ] [A2 FO Roots] The placement ghost's cell overlay is centred on the ghost; it does not show the station grid's cells, which run from the map's corner (`crates/sta64_ui/src/ui/hud/ghost.rs`).
- [ ] [A2 FO Roots] Orbital sites (a planet's orbit) keep exact rectangles in STA64's grid layer; the engine's orbital placement test does not consult the station grid at all.
