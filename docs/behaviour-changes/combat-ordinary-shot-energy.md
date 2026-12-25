# PR #2685: Regular shots cost special energy, and launched specials cost what their ordnance names

Evidence grade: measured in Fleet Operations 4 and Roots (guns that run dry and refill); read from the executables and the hooks, static, for the rest. Fleet Operations 3.x was not run.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Ordnance `specialEnergyCost` on a regular weapon | A2, Fo3, FleetOps4, Fo4 | Fired for free | Each volley needs and takes it; short of it the gun is silent and its order stands. In Fleet Operations 3.x, and under the Fleet Operations 4 rule set that comes with Roots, this reaches ordinary ships and platforms: most fire on at the pace of their regeneration, a few without regeneration fall silent for good. In stock Armada II no regular gun falls silent. Granted weapons and `resupplyweapon` pay as well | Every launcher class of the engine tests and pays the ordnance's cost |
| `specialEnergyCost` in both the weapon and the ordnance of a launched special | A2, Fo3, FleetOps4, Fo4 | The weapon's own | The ordnance's; none when the ordnance has no key. Some special beams that were free now cost energy, in stock Armada II too | The launchers never read the weapon's own key |
| `specialEnergyCost` of a colonizing beam and of a cannon that fires at terrain only | A2, Fo3, FleetOps4, Fo4 | The weapon's own first | The ordnance's | The same launcher rule |
| `alwaysDeductValues` | Fo3, FleetOps4, Fo4 | Read, no effect | With a target in hand, a volley that finds nobody pays its energy and reloads | The hooks charge the empty cycle |
| Negative `specialEnergyCost` on a regular weapon's ordnance | A2, Fo3, FleetOps4, Fo4 | No effect | Each volley gives energy, up to the maximum | The payment is a plain subtraction |
