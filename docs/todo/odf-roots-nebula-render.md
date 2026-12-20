# Roots keys: nebula tumble pace and special ordnance lights (odf/roots-nebula-render)

## Needs your check

- [?] Nebula tumble and pulse: at 2x game speed a stock nebula turns and pulses at the same pace as at 1x, and stops while paused. Bench (#1772): the original's step rate in fullscreen against windowed (static: once per drawn frame, waiting for the refresh in fullscreen).
- [?] A black hole creator or flux wave whose ODF sets `lightColor` lights the hulls around it while its model shows. Bench (#1772): the same weapon in stock Armada II at the highest graphics detail.

## Follow-ups

- [ ] Ordnance lights and the graphics detail level: the engine registers an ordnance's light only above the middle of its five detail levels. Stock Armada II starts a fresh profile at the middle level (no ordnance lights); the Fleet Operations hooks (FO 3.x, FO 4, Roots) start at the top level and read the player's level from their own settings file (lights on by default). Object lights under the hooks have no detail gate. STA64 always lights ordnance, which matches the Fleet Operations default only; for stock Armada II it needs a graphics detail setting mapped to the engine's levels (shared with the starfield's detail row, `starfield-quad-size.md`) to gate the shot and special ordnance lights (read from the executable and the hooks, static).
- [ ] Nebula tumble: the original also skips its game cycles while a mission script pauses the game; STA64's step follows only the player's pause (read from the executable, static; rare).
