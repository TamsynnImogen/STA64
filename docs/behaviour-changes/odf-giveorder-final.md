# PR #2156: Mine orders: attack conversion, kept node and load order

Evidence grade for every row: read from the executables, static (stock Armada II; Roots and the Fleet Operations 3.x and Evolution hooks run the same target and fire routines). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a Mine order aimed at a live object that is no node and no transfer station, given to a freighter with `weaponIndexForShips` | Sta2Classic, Fo3, FleetOps4, Fo4 | only an enemy craft or station was attacked; on any other object a script's order kept the Mine order and a player's was refused | the order is taken as an attack with that weapon whatever the object's owner or kind; the freighter drops its node and stops mining, and the weapon fires only where its own target rule allows (a hardpoint weapon only at an enemy craft or station); a running attack, beam or script order of the freighter ends | the engine converts the order without an owner or kind test and clears the node; its weapon's fire test then decides |
| an empty freighter's node after a move, an attack or another order that is no stop and no Mine | Sta2Classic, Fo3, FleetOps4, Fo4 | the node was dropped with the mining record | an idle record keeps the node while the node lives; a script Mine on an object that is no node sends the freighter back there; it counts for a computer player's freighters-per-node limit; a stop clears it | the engine's node field is cleared only by a Mine without a target, a Mine turned attack and a stop |
