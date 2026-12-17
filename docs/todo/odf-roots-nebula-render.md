# Roots keys: nebula tumble pace and special ordnance lights (odf/roots-nebula-render)

## Needs your check

- [?] Nebula tumble and pulse: at 2x game speed a stock nebula turns and pulses at the same pace as at 1x, and stops while paused. Bench (#1772): the original's step rate in fullscreen against windowed (static: once per drawn frame, waiting for the refresh in fullscreen).
- [?] A black hole creator or flux wave whose ODF sets `lightColor` lights the hulls around it while its model shows. Bench (#1772): the same weapon in stock Armada II at the highest graphics detail.

## Follow-ups

- [ ] Ordnance lights and the graphics detail level (every game): the original registers an ordnance's light only above the middle graphics detail level (its default), so with a fresh profile no shot or special ordnance lights a hull; STA64 always lights them. Needs a graphics detail setting in STA64 (shared with the starfield's detail row, `starfield-quad-size.md`), then gate the shot, special ordnance and object lights on it (read from the executable, static).
- [ ] Nebula tumble: the original also skips its game cycles while a mission script pauses the game; STA64's step follows only the player's pause (read from the executable, static; rare).
