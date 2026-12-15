# Nanite panel drift (#1753)

## Needs your check

- [x] Bench (#1772): the original steps once per simulation tick, by whole pixels in the HUD's layout space, with no time scaling and no steps while paused; STA64 does the same (measured).
- [?] Bench (#1772): which HUD panels drift in stock Armada II (the original asks each interface whether it is movable); STA64 moves the cfg's visible panels, the command palette and the minimap.

## Follow-ups

- [ ] Armada I: trace what reads the nanite keys and how the scramble looks there (static), then replace the button trade on its HUD.
- [x] The info panel's home is its size when the scramble starts; a node of a taller info variant that appears mid-scramble does not move. (accepted: Taller info variant mid-scramble edge case)
- [ ] Return branch: only the straight glide is ported; the end of the scramble snaps panels home (the original's clean-up is not decoded).
