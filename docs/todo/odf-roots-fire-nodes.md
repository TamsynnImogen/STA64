# Firing nodes per shot and planets in the line of fire (#2181, part of #883)

## Needs your check

- [?] Armada II family: a ship with several listed weapon nodes fires each shot from the node nearest its target, and a planet between a node and the target moves the shot to another node; with every node behind the planet the weapon stays silent, a ship ordered to attack keeps closing until it has a line of fire, and an idle ship picks a target it can see past the planet. A Fleet Operations cannon with `HardpointShift` alternates between its two best nodes. Check a multi-node ship's shots leave from the near side, and that a ship behind a planet does not shoot through it. (build-ready: A2, FO 3.x, FO 4, Roots: as stated (executable, static))
- [?] `HardpointShift` with extra targets (Fleet Operations cannons with `maxExtraTargets`): STA64 picks every target of one volley with the node remembered before the volley, and the volley's last shot sets the node the next volley passes over. Whether the original remembers per shot within a volley is not read. (bench: FO 3.x, FO 4, Roots: a `HardpointShift` cannon with two nodes and extra targets firing at two craft; do the volley's shots leave from one node or alternate, and which node does the next volley skip?)

## Follow-ups

- [ ] Energy before the node pick: the original spends a special weapon's energy before it picks the node and does not refund it when no node is usable; STA64 picks first and spends nothing (specials only, dormant in shipped data; read from the executable, static).
- [ ] Beam break by a planet: an active beam is cancelled when a planet lies across the line from the shooter's centre to the target; whether the original tests from the firing node there is not read.
- [ ] The drawing finds the chosen node by counting the listed names the drawn model has; a drawn model whose node names differ from the simulation's model falls back to the old drawing.
