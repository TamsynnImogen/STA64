# PR #2699: A match saved on any tick plays on the same after loading

## Follow-ups

- [ ] Saves: the test that saves and loads a match before every tick (`snapshot/every_tick_tests.rs`) has no mining, colonies, wormholes, replacement weapons or nebulae in its long match; add them, as state lost by a save there would go unnoticed.
- [ ] Saves: the miners an order took off their work in the step in which a script pauses the match (`Economy::announce`, saved in `snapshot::NextTickRec`) have no test: save and load during the pause and compare the `MinerPhase` events after it.
