# Move orders take a goal height (PR #2014)

## Needs your check

- [?] Order point in Armada II content: hold Shift and move the mouse up and down; the white square rises and falls with a green post above the zero plane and a red one at or below it; a right-click sends the selection to that height; Tab with right-clicks lays waypoints that run in order. Compare with the original (bench checklist #1772).
- [?] Fleet Operations and Roots with their shipped config: Shift lifts nothing, the square shows without posts, and Shift still queues; Roots puts point orders on the zero plane.

## Follow-ups

- [ ] Order point, where mode 1 (the shipped Fleet Operations 3.x and 4.0 value): the original's tactical camera point of interest is stood in for by the orbit camera's look-at height; what height it gives in ordinary play is a bench question (#1772).
- [ ] Order point, where mode 3: the craft's path end is stood in for by the destination the client last ordered; the sim's view carries no path.
- [ ] Order point: whether Esc or another key cancels a lift is not established (static reading found none; bench #1772).
- [ ] Order point: the feel of the lift at the default zoom (world units per pixel) and the sideways drift of the frozen point are not measured (bench #1772).
- [ ] Order point: the match's map-depth option swaps in other combat floor and ceiling entries in the original; STA64 has no map-depth option and clamps to `SHIP_COMBAT_FLOOR` and `SHIP_COMBAT_CEILING`. Which game types keep the plain entries and whether a map carries its own bounds is open (bench #1772).
- [ ] Order point: the posts with the grid off (grid mode "none") and the posts of every visible unit in grid mode 1 are not drawn; only the hovered unit's post is (bench #1772).
- [ ] Order point: `GRID_FX_MAX_SIZE` absent uses an interim square size; the executable's default was not read. The order ring at the 3D point after a move is not drawn.
- [ ] Order point: the armed build placement still uses the builder's height; the original's build placement point may follow the order point too (static follow-up).
- [ ] Tab waypoints: an armed command's path (the original queues the path with the current cursor action) is not modelled except Armada I's armed patrol; the waypoints are moves only. The armed Armada I patrol still reads Tab directly, not the rebindable `enter_waypoint`.
- [ ] Tab waypoints: that the first leg replaces the selection's orders (rather than queueing behind them) is STA64's reading, not measured.
- [ ] Order point in Armada I: no square or post is drawn; whether Armada I draws any order point marker is not established.
