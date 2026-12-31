# PR #0: Faults between the packages of the second backlog batch

Evidence grade for every row unless it says otherwise: STA64's own rule (a ship must never stand still for good; one
order ends the work another began). "Family": Armada II, Fleet Operations 3.x and 4, Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A craft that retreats to a yard of its own accord | all with yards | stayed in its movement group, whose leader could pull it back | leaves the group, as on a repair order | the retreat is a repair order in all but name |
| A craft that falls back to a spot at its base (no yard) | Fleet Operations 3.x and 4, Roots | stayed in its movement group; the others followed their leader home | leaves the group | as above |
| A repair order to a selection in a movement group | all | every craft of the selection left the group, damaged or not | only the craft a yard takes and the repair ships sent to a target leave | the others go on with their work, which is the group's move |
| A computer player's colony ship that lacks crew or special energy | family | was sent to a planet every round and refused there, so it stood for good, and its planet stayed reserved | is left out of the planet hand-out; one short of crew goes to a yard that takes it | not measured in the originals; nothing else gives it crew back |
| An escort's ward that can no longer move, with a wormhole ahead | family | the escort went through and waited on the far side | the escort stays with the ward | the wait was for a ward that follows |
| An escort that changes sides on its way to a gate | family | kept following its old side's ship through the gate | follows nobody | a change of owner ends the craft's orders |
| An escort sent to a temporary gate | family | was given the same order again every tick | is sent once | one order, one acknowledgement |
| An escort whose class is swapped or that is promoted | family | forgot the gate it was going to and the ship it followed | the new craft keeps both | the new craft carries the old one's orders |
| The kill of a craft replaced through a weapon or a script | all | no credit when the last attacker had been replaced | the successor takes the credit | as for a class swap (not measured) |
| Orders given inside a command: a held special's stop, a special's follow-up order, the follow-up of an order queue | all | did not end the craft's recycling, yard trip, colonising or group | end them as the same order from the player does | one rule for an order, whoever gives it |
| A trade route order | all | left the ship in a yard's line or being recycled | ends both | as above |
| A repair or decommission order to a colonising ship | all | the colonising went on beside the new work | it ends, as for a move | as above |
| A yard that is being recycled | all | still took ships for repair and for recycling | takes no new ones; a ship looking for a yard picks another. Ships already in its lines keep their place while it stands | the yard is going |
| A yard and ships decommissioned in one order | all | a ship with a lower id than the yard was sent to it | the yard goes, the ships are sent to another yard or stay | the result must not hang on ids |
| A planet the map gives to a seat that is not in the match, for a computer player | family | counted as free: a ship that cannot cleanse was ordered there every period and refused | counts as somebody's, as the colonise order has it | the planner and the order must agree |
| A computer siege fleet's cloaked spotter | family | stayed on green alert when it was no longer the spotter | goes back to red alert | green alert was for spotting only |
| A ship that gives up its way to a repair yard | all | told its player nothing | says the line of an order that fell short; a computer player's ship tells nobody | the player ordered the trip |
| One Stop press on ships and yards together | family, stock HUD keys | each order was acknowledged, two lines at once | one acknowledgement, by the selection | one command |
| A building site lost with its rig | all | counted as a second loss on the computer players' maps | only the rig counts | a site is no finished unit |
| A building site whose rig dies (drawing) | family, Native | vanished | the faces revealed so far fly apart; a rig removed by script leaves none | Armada II: read from the executable, static; the Fleet Operations and Roots engines keep the routine; Armada I not read, unchanged |
