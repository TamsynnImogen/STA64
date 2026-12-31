# PR #NNNN: Weapons: where shots start and hit

Evidence grade for every row: read from the executables, static, unless the row names another. Where a row says "Armada II family" it means stock Armada II, Fleet Operations 3 and 4 and Roots; the hooks leave these rules alone unless named.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Artillery round (`classLabel = "artillery"`), start | Armada II family | the ship's centre | the node of `weaponHardpoints#` nearest the point fired at, first listed winning ties; no planet test; a list without a usable node fires nothing | the engine starts the round at that node |
| Hull hit on a craft that cannot die, below a tenth of its hull | Armada II family | the hull stayed where it was | the hull rises to that tenth and the hit takes nothing; also from a nebula and a hull drain | the engine's hull write has the tenth as its lower limit |
| Reflected shot or beam | Armada II family | lost the location it rolled, rolled again at the hit and landed at the centre | keeps the location and lands on that location's node on the shooter, the one nearest the point it had reached | the engine re-aims the shot and rolls nothing |
| Shot whose target is replaced on the way | all | kept the old unit's node number, on whatever list the new unit has | picks the node nearest the shot on the new unit's list; none: the centre | ours: the old number means nothing on another list |
| Blast, or a shot whose shooter is gone, on a ship with sectors of its own (`forwardShieldStrength` and the other three) | Armada II family | drained the one sector it landed on, let the rest through to the hull and reported the shields down | takes from the whole charge, every sector losing the same share; the shields are down when all are empty | read from the source of the extension that adds the sectors, static |
| `restrictFireArc`, `fireArc` on a weapon gained in play | Fleet Operations 3 and 4, Roots | fired all round | the weapon's own arc limits it | the engine tests the class's keys for any slot |
| `restrictFireArc` on a craft with `physics = "borg"` | Armada II family | the arc was about the nose | about the side the craft leads with | the control answers that side as the craft's facing |
| Repulsion field (`rfield`) fired by a `cannonimp` | Fleet Operations 4, Roots | hit at once | flies to its target like a launcher's | read from the hook, static |
| Repulsion field on a station | Armada II family | did its ordnance damage | does nothing | the ordnance's hit returns at once for a station |
