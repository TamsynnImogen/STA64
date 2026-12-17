# Firing nodes per shot and planets in the line of fire (#NUMBER, part of #883)

## Needs your check

- [?] Armada II family: a ship with several listed weapon nodes fires each shot from the node nearest its target, and a planet between a node and the target moves the shot to another node; with every node behind the planet the weapon stays silent until the line clears. Check a multi-node ship's shots leave from the near side, and that a ship behind a planet does not shoot through it. (build-ready: A2, FO 3.x, FO 4, Roots: as stated (executable, static))

## Follow-ups

- [ ] `HardpointShift` in the simulation: with the flag a Fleet Operations cannon skips the node it fired from last unless no other node is usable, so its shots alternate between the best and second best usable nodes, and the cannon cycle reset clears the remembered node. STA64's simulation launches every such shot from the nearest usable node (INTERIM); only the drawing alternates. Needs the remembered node per mount in the simulation's state. (build-ready: FO 3.x, FO 4, Roots: as stated (hook, static))
- [ ] Energy before the node pick: the original spends a special weapon's energy before it picks the node and does not refund it when no node is usable; STA64 picks first and spends nothing (specials only, dormant in shipped data; read from the executable, static).
- [ ] Beam break by a planet: an active beam is cancelled when a planet lies across the line from the shooter's centre to the target; whether the original tests from the firing node there is not read.
- [ ] The drawing finds the chosen node by counting the listed names the drawn model has; a drawn model whose node names differ from the simulation's model falls back to the old drawing.
