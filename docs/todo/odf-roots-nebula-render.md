# Roots keys: nebula tumble pace and special ordnance lights (odf/roots-nebula-render)

## Needs your check

- [?] Nebula tumble and pulse: at 2x game speed a stock nebula turns and pulses at the same pace as at 1x, and stops while paused. Bench (#2946): the original's step rate in fullscreen against windowed (static: once per drawn frame, waiting for the refresh in fullscreen).
- [?] A black hole creator or flux wave whose ODF sets `lightColor` lights the hulls around it while its model shows. Bench (#2946): the same weapon in stock Armada II at the highest graphics detail.

## Follow-ups

- [ ] Stock Armada II: ordnance lights show only above the middle detail level (off in a fresh profile); FO games start at the top. STA64 always lights shots: gate them by the existing `graphics_detail` setting, with a per-game default.
