# Construction rig and map-object defaults per game (#2241)

## Follow-ups

- [ ] Drone-type special weapons read `workerBeeName`, `weldingBeamSprite` and `weldingBeamWidth` in the Armada II family; STA64 draws no drone bees yet (#2240).
- [ ] Race `name`: the originals look races up by exact, case-sensitive name and turn a nameless race into a placeholder race; STA64 lower-cases and skips it (dormant in every install's data; #1793).
- [ ] Armada I: `buildAnimation` on a starbase, the absent `fieldRadius` default and the wormhole `openScale` / `closedScale` defaults are not applied as in the original (Armada I paused; dormant in its data).
- [ ] `atmosphereTint`: the tint-before-clamp order lives in the shader and has no automated frame check; check it with a race whose tint is not white in a Stock-look frame test when one covers planet shells.
