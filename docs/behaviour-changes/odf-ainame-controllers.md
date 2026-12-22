# PR #2509: aiName: controller idle routines, hidden pods and objects without a controller

Evidence grade: read from the executable, static (stock Armada II; the Fleet Operations hooks and Roots read from the hooks, static, where they differ).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `aiName` trader controller | Sta2Classic, Fo3, FleetOps4, Fo4 | an armed unit naming it fired, picked targets and cast specials as a craft | fires nothing, picks no target and casts no special on its own; still takes orders | the trader controller's routine has no combat at all |
| `aiName` mine controller | Sta2Classic, Fo3, FleetOps4, Fo4 | took orders and fought as a craft | carries out no order and fires and casts nothing on its own (a mine array's own chase is unchanged) | the mine controller runs its own update that never reads orders |
| `aiName` colony ship, cargo ship, missile, salvage, repair ship controllers on a station class | Sta2Classic, Fo3, FleetOps4, Fo4 | the starbase's idle routine (by class label) | the craft's idle routine (assist included) | these controllers inherit the craft controller's idle routine whatever the class |
| idle repair search | Sta2Classic, Fo3, FleetOps4, Fo4 | a repair ship naming the craft controller (or another controller with the craft routine) searched on its own | only a repair ship naming the repair ship controller searches | the search is the repair ship controller's own idle step |
| idle repair search, special-weapon autonomy | Sta2Classic, Fo3, FleetOps4 | searched at high movement autonomy whatever the special-weapon autonomy | searches only while the special-weapon autonomy is above the lowest | the search tests both autonomies; Roots changes this routine and keeps the old rule (not read yet) |
| object without a controller: alert | Sta2Classic, Fo3, FleetOps4, Fo4 | a script's alert, the class's green default, the producer's level and the cloak's raise to yellow all applied | stays at red; every setter does nothing | the level belongs to the controller and the engine answers red without one |
| object without a controller: autonomy shown | Sta2Classic, Fo3, FleetOps4, Fo4 | the stored or default levels | high movement, lowest special-weapon autonomy | the engine's answers without a controller |
| object without a controller: `InStopMode`, `OutOfSpecialAttackMode` | Sta2Classic, Fo3, FleetOps4, Fo4 | true for an idle unit | false (as `InAttackMode`) | no process, so no mode |
| object without a controller: mission script `Cloak`/`Decloak` | Sta2Classic, Fo3, FleetOps4, Fo4 | refused with every other order | carried out (a player's cloak order is still refused) | the script call writes the object directly, past the controller |
| hidden helper pod (`classLabel` pod) naming a controller | Sta2Classic, Fo3, FleetOps4, Fo4 | never cast a special on its own (kept as an inert prop) | casts as its controller's routine allows (the starbase controller's only for a computer player under the Fleet Operations hooks and Roots, where every station casts) | the pod is a craft in the original and its controller runs |
