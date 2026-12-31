# Order square, order ring, laid paths and map lines (PR #0000)

## Needs your check

- [?] The order ring after a move to open space, in each game: a white square at the point that turns and shrinks away within a moment. It is drawn as an outline, like the order point's square; the originals draw a sprite quad whose picture was not read.
- [?] Armada I: the white square at the order point while a selection could be sent there, without a height post.
- [?] Fleet Operations: the range rings and the fire arc preview stay on a moving ship and on the placement ghost without trailing them.

## Follow-ups

- [ ] Order ring: its life is counted in drawn frames once a frame takes longer than `GRID_FX_GROWTH_INTERVAL`, as in the originals (one step per drawn frame at most; read from the executables, static), so it goes faster at a higher frame rate. Kept as the originals have it; say so if a fixed time is wanted.
- [ ] Order ring: a building placed with the command's click, the points of a path sent when the waypoint key is let go, and a move given on the minimap leave no ring. Whether the originals add one there was not read.
- [ ] Order ring and order point square: the picture the originals draw on the quad (STA64 draws outlines) is not read.
- [ ] Armed Patrol with a laid path in the Armada II family: a path of one point becomes a plain move, as in Armada I (measured there). Whether the Armada II family loops between the craft's place and that one point was not read.
- [ ] Patrol, left from the older list (#1474): the Armada II player patrol's halt at red alert needs the sim (a patrol that stands still and turns to a fire target within the craft's assess radius, and flies on when none is left: read from the executable, static; the radius itself and how the turn is flown were not read); the marker the originals draw at laid points and Armada I's rule for points laid before Patrol is armed are not read.
- [ ] The order point's marks are hidden while the menu, a mission window, the chat box or the editor has the input; whether the originals keep the square under their own menu was not read (the point is not tracked there in STA64).
