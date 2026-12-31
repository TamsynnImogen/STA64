# Nanite panel drift (#1753)

## Needs your check

- [x] Bench (#1772): the original steps once per simulation tick, by whole pixels in the HUD's layout space, with no time scaling and no steps while paused; STA64 does the same (measured).
- [ ] Stock Armada II: only these parts drift: cinematic view, minimap, ship display, command palette, button panel, resource panel and replay panel. The communication, objectives, message and pause windows stay (read from the executable, static). STA64 moves every visible panel of the cfg.

## Follow-ups

- [ ] Armada I nanites: the same panel scramble as Armada II: `movementSpeed`, `minTime`, `maxTime`, `startReturnTime` from the nanite weapon's ODF drive the drift, bounce and return of the HUD panels on the hit player's client only, by whole pixels per step within the cfg canvas; an AI target only gets its AI disable timer. When the hit unit is destroyed while time remains, the scramble moves to another unit of the same team with the time left. Replace the button trade on the Armada I HUD with this drift (same code path as the Armada II port). (build-ready: A1: reader of the four keys and the scramble class with the same simulate, return and end rules as Armada II (executable, static). A2, FO 3.x, FO 4, Roots: rule in the nanite drift lines (executable, static))
- [x] The info panel's home is its size when the scramble starts; a node of a taller info variant that appears mid-scramble does not move. (accepted: Taller info variant mid-scramble edge case)
- [ ] Return branch: when the remaining time drops below `startReturnTime`, each panel's velocity is set once to (home position minus current position) divided by the remaining time, then each step adds velocity times the step time to a sub-pixel accumulator and moves the panel by the whole pixels in it (keeping the fraction); when the effect ends the panels are set exactly to their saved home rectangles. If the hit unit is destroyed while time remains, the effect is handed to another unit of the same team (same panels, homes and keys, time left) instead of ending. STA64's straight glide and end snap match; add the hand-over. (build-ready: A2, FO 3.x, FO 4, Roots: as stated (executable, static; no hook touches the routines, Roots unchanged). A1: same (executable, static))
