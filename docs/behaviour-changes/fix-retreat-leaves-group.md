# PR #2973: A computer player's ship that retreats leaves its movement group

Evidence grade: STA64's own rule (groups stay together; a group must not follow one ship out of the fight). Not measured in the originals.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A computer player's craft that retreats to a repair yard of its own accord (`retreatStrength`, `crewRetreatRatio`) | all with yards | Stayed in its movement group. As the group's leader it took the others along to the yard; as a follower it was steered back to its place | Leaves the group, as on a repair order; the others elect a leader and fly on to the group's goal | The retreat is a repair order in all but name |
| A computer player's craft without a yard that falls back to a spot at its base | Fleet Operations 3.x and 4, Roots | Stayed in its movement group; the others followed their leader home | Leaves the group | As above |
