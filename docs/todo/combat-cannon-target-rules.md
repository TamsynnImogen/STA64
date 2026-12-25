# Multi-target cannons choose their further targets as the originals do

- [ ] `autoTargetClosest = 0` (Fleet Operations 3.x, 4.0 and Roots): the further targets come in the order the engine's area search meets them; STA64 takes the order the units were made. The engine's order was not compared.
- [x] Roots: a `cannonimp` whose ordnance has a negative `specialEnergyCost` takes any object, not only craft and stations (read from the Roots hook, static). Only effect objects use it, so it goes with their weapons (#2568). (done: `combat::cannon_targets`, combat/effect-object-launchers)
