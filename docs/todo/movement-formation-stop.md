# Movement: an order to a whole formation reaches every ship (#2677)

## Follow-ups

- [ ] Armada II family: a formation move gives every ship of the ordered group its place before the orders go out and asks no ship whether it will accept, so a ship that refuses keeps its place (read from the executable, static). In STA64 such a ship leaves the formation move and may stop early (#2677). What an attack order on a mixed selection does was not read.
- [ ] A ship ordered to attack a target its team cannot see keeps its last course, that of an old move too, until the target is seen (`steer_attackers`). The originals were not checked for this (#2677).
- [ ] A special with `warpEnable` ordered out of reach does not clear the ship's course, so a leader or a single ship flies on to its old destination when the special is done or its target is lost. The rule elsewhere is that such an order replaces the move. Not tested, and the originals were not checked for this (#2677).
