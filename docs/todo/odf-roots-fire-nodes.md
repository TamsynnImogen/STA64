# Firing nodes per shot and planets in the line of fire (#2181, part of #883)

## Needs your check

- [?] `HardpointShift` with extra targets (Fleet Operations cannons with `maxExtraTargets`): STA64 picks every target of one volley with the node remembered before the volley, and the volley's last shot sets the node the next volley passes over. Whether the original remembers per shot within a volley is not read. (bench: FO 3.x, FO 4, Roots: a `HardpointShift` cannon with two nodes and extra targets firing at two craft; do the volley's shots leave from one node or alternate, and which node does the next volley skip?)

## Follow-ups

- [ ] Beam break by a planet: an active beam is cancelled when a planet lies across the line from the shooter's centre to the target; whether the original tests from the firing node there is not read.
- [ ] The drawing finds the chosen node by counting the listed names the drawn model has; a drawn model whose node names differ from the simulation's model falls back to the old drawing.
