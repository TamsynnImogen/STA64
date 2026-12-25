# Movement: an order to a whole formation reaches every ship (#2677)

## Follow-ups

- [ ] A ship that refuses an order (an attack given to an unarmed ship, for example) still leaves its formation move when another ship of the same order takes it. It keeps only the last place it was steered to and may stop early. Whether the originals keep such a ship in the group was not checked (#2677).
- [ ] A ship ordered to attack a target its team cannot see keeps its last course, that of an old move too, until the target is seen (`steer_attackers`). The originals were not checked for this (#2677).
- [ ] A special with `warpEnable` ordered out of reach does not clear the ship's course, so a leader or a single ship flies on to its old destination when the special is done or its target is lost. The rule elsewhere is that such an order replaces the move. Not tested, and the originals were not checked for this (#2677).
