# PR #2715: A shot whose shooter is gone is no attack, and point defence answers registered enemy hits

Corrects #2687, whose table said that a computer player's or a mission's fleets also count a hit "whose shooter is already gone". That holds for the ring of an artillery round only.

Evidence grade: read from the executable and the Fleet Operations hooks, static; not measured. Armada I was not read; Native follows the same rules by our own choice.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A shot lands on a ship of a computer player's or a mission's fleet after its shooter is gone | Sta2Classic, Fo3, FleetOps4, Fo4 (Native: mission fleets) | Counted as an attack on the fleet | Not counted. An artillery round's ring still is | The engine asks the shot for its shooter and stops when there is none; the ring carries a team |
| What makes the computer player switch point defence on | all six | An enemy's shot at the unit, or any hit by an enemy | A hit that the unit registers, by an enemy: not a shot under way, not a hit of ordnance with `registerTargetHit = 0`, not a repulsion wave (but in Armada I). The first shot therefore gets through | The original's choice reads the time of the last registered enemy hit. It also asks for more than two allies near, which STA64 does not yet |
| An artillery round's ring hits after its shooter is gone, and point defence | all six | Not counted | Counted | As above |
| What keeps it on | all six | An enemy's shot or hit in the last three seconds | The same, but for hits that are not registered. Three quiet seconds still switch it off | STA64's own rule for now. The computer player of the original never switches it off, only empty energy does (read from the executable, static); open in docs/todo/combat-registered-hits.md |
