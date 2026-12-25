# PR #2181: Roots keys: firing nodes per shot and planets in the line of fire, as in the original

Evidence grade for every row: read from the executables and hooks, static (stock Armada II,
both Fleet Operations hook builds, Roots), except the FO 3.x row (read from the hook, static;
not measured, INTERIM).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| launch point of a shot | Sta2Classic, Fo3, FleetOps4, Fo4 | a torpedo left from its slot's first listed node, every other projectile from the unit's centre | every shot leaves from one node of its weapon's list: the node nearest the target's centre whose line to the target no planet blocks, the first listed winning ties | the engines fire each shot from the node they pick for it |
| drawn muzzle and aim node | Sta2Classic, Fo3, FleetOps4, Fo4 | the muzzle was drawn at the slot's first name (FleetOps4 cannons: an alternation the drawing chose itself); the drawing chose its own aim node nearest that muzzle | the muzzle and the aim node are the ones the simulation chose for the shot | one choice for the simulation and the drawing |
| `HardpointShift` | Fo3, FleetOps4, Fo4 | the simulation launched from the slot's first node | the node fired from last is passed over unless no other is usable, so shots alternate between the best two usable nodes; the cannon cycle reset forgets it | the hooks' cannon class replaces the node pick that way |
| target choice behind a planet | Sta2Classic, Fo3, FleetOps4, Fo4 | the best-scoring enemy was chosen whatever lay between | a candidate behind a planet (line from the shooter's centre) is passed over before the best is chosen | misread, and taken back by combat/auto-targets: the engines' choice does not ask for planets |
| attack approach behind a planet | Sta2Classic, Fo3, FleetOps4, Fo4 | an attacker in range stopped | an attacker whose line to the target a planet blocks keeps closing | the engines' move-closer test asks the planet test too |
| facing blend's firing node | Sta2Classic, Fo3, FleetOps4, Fo4 | the listed node nearest the target, planets not tested | the node the shot leaves from | the same pick |
| planets in the line of fire | Sta2Classic, Fo3, FleetOps4, Fo4 | shots and target choice passed through planets | a planet (planet class, not background planets or moons) whose bounding sphere lies across a node's line to the target makes that node unusable; a target no node can fire at is not chosen | the engines' line-of-fire test |
| no usable node | Sta2Classic, Fo3, FleetOps4, Fo4 | the weapon fired from the unit's centre | the weapon does not fire, keeps its reload and makes no sound | the engines skip the shot when no node is usable |
| `weaponHardpoints#` absent or empty, or naming only nodes the model lacks | Sta2Classic, Fo3, FleetOps4, Fo4 | the weapon fired from the model root | the weapon never fires | the engines keep an empty list and have no root fallback |
| `extraWeaponHardpoints` absent (INTERIM) | Fo3 | a weapon gained in play fired from the first weapon slot's list | it has no list and never fires | FO 3.x's hook hands it no valid list; what the game then does is not measured |
