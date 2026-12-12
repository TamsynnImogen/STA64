# Nanite panel drift (#1753)

## Needs your check

- [?] Bench (#1772): does the original's scramble step once per simulation tick or once per drawn frame? STA64 steps per tick (whole pixels per step).
- [?] Bench (#1772): which HUD panels drift in stock Armada II (the original asks each interface whether it is movable); STA64 moves the cfg's visible panels, the command palette and the minimap.
- [?] Bench (#1772): drift distance at a window larger than the original's resolutions: STA64 moves whole window pixels, not scaled with the HUD.

## Follow-ups

- [ ] Armada I: trace what reads the nanite keys and how the scramble looks there (static), then replace the button trade on its HUD.
- [ ] The info panel's home is its size when the scramble starts; a node of a taller info variant that appears mid-scramble does not move.
- [ ] Return branch: only the straight glide is ported; the end of the scramble snaps panels home (the original's clean-up is not decoded).
