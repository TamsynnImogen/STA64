# Move orders take a goal height (PR #2014)

## Needs your check

- [?] Order point in Armada II content: hold Shift and move the mouse up and down; the white square rises and falls with a green post above the zero plane and a red one at or below it; a right-click sends the selection to that height; Tab with right-clicks lays waypoints that run in order. Compare with the original (bench checklist #1772).
- [?] Fleet Operations and Roots with their shipped config: Shift lifts nothing, the square shows without posts, and Shift still queues; Roots puts point orders on the zero plane.

## Follow-ups

- [ ] Order point, where mode 1 (the shipped Fleet Operations 3.x and 4.0 value): the original's tactical camera point of interest is stood in for by the orbit camera's look-at height; what height it gives in ordinary play is a bench question (#1772).
- [x] Order point, where mode 3: the craft's path end is stood in for by the destination the client last ordered; the sim's view carries no path. (accepted: Path end stood in by last ordered destination; interim with no visible effect)
- [ ] Order point: whether Esc or another key cancels a lift is not established (static reading found none; bench #1772).
- [ ] Order point: the feel of the lift at the default zoom (world units per pixel) and the sideways drift of the frozen point are not measured (bench #1772).
- [ ] Order point and movement: add the map-depth match option and clamp to the pair it selects (scripted missions always the plain pair); a loaded map's own height bounds are replaced, a saved game keeps its stored ones. (fix: When a map is loaded (not a saved game) the engine replaces the map's stored height bounds: a scripted mission always takes the plain `SHIP_COMBAT_FLOOR`/`SHIP_COMBAT_CEILING`; every other game type takes the pair the match's map-depth option selects (`SKINNY_SHIP_COMBAT_*` for the shallow setting, the plain pair for the normal one, `DEEP_SPACE_SHIP_COMBAT_*` for the deep one). A saved game keeps the bounds it stored. The same bounds also clamp ship heights in movement; read from the executable, static)
- [ ] Order point: the posts with the grid off (grid mode "none") and the posts of every visible unit in grid mode 1 are not drawn; only the hovered unit's post is (bench #1772).
- [ ] Order point: `GRID_FX_MAX_SIZE` absent uses an interim square size; the executable's default was not read. The order ring at the 3D point after a move is not drawn.
- [ ] Order point: Build placement: put the armed build placement at the order point (the profile's where height, and the Shift lift where the gesture exists) instead of the builder's height. (fix: An armed left-click, build placement included, hands the palette the same 3D order point that right-click moves use, height included. So the placement point follows the order point: its height comes from the where rule of the profile (path-end mean, camera interest or zero), and in stock Armada II also from a Shift lift. The builder's own height is not used; read from the executable, static)
- [ ] Tab waypoints: an armed command's path (the original queues the path with the current cursor action) is not modelled except Armada I's armed patrol; the waypoints are moves only. The armed Armada I patrol still reads Tab directly, not the rebindable `enter_waypoint`.
- [ ] Tab waypoints: that the first leg replaces the selection's orders (rather than queueing behind them) is STA64's reading, not measured.
- [ ] Order point in Armada I: draw the flat cursor square at the order point on the mid plane (focused view, cursor on the grid, nothing hovered; no height post), and the grid-effect ring at the point after a point order without a target. (fix: Armada I does draw order-point feedback, but no height post. While the 3D view has focus, the cursor is on the grid and no object is under it, a flat square sized from `GRID_FX_MAX_SIZE` is drawn at the cursor's point on the order plane. A point order without a target also adds a growing grid-effect ring at that point (the `GRID_FX_*` keys); read from the executable, static)

## Review follow-ups

- [ ] Tab waypoints: with `enter_waypoint` rebound away from Tab, the path's "laid" flag is reset only by the waypoint key's next press, so a Tab release after laying with the other key does not cycle the strategic icons until then.
- [ ] Order point: the square and posts (`where_point::draw`) are not gated like the input chain (in-game menu open, edit mode, chat open); they can stay drawn at the last point while input is paused.
- [ ] Order point: a Shift-click or Shift band that leaves the selection unchanged keeps whatever height the mouse travel between the Shift press and the click gave (the original behaves the same by static reading; check on the bench, #1772).
- [ ] Order point: with a combat floor or ceiling entry absent from the header, use the Armada II executable's own default in the Armada II family (named constants, read from the executable, static). (fix: The Armada II family has its own executable defaults for all six combat floor and ceiling entries (plain, shallow and deep pairs); with an entry absent from the header, use the Armada II default, not Armada I's; read from the executable, static)
