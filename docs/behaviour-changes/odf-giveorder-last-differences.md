# PR #2153: Mine orders: last three giveOrder differences closed

Evidence grade for every row: read from the executables, static (stock Armada II, Fleet Operations 3.x, Evolution and Roots). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a mission's Mine order aimed at a live object that is no node, no transfer station and no ships-weapon target | Sta2Classic, Fo3, FleetOps4, Fo4 | the freighter dropped its node and its remembered station and mined on without a node (inferred) | the freighter keeps its node and its remembered station: one working a node goes on with it, one without a node picks its own | the engine sets the Mine command and clears neither; only a Mine without a target or a stop does |
| an empty freighter's carried resource after its work ends (a move, an attack, no node left, its node gone) | Sta2Classic, Fo3, FleetOps4, Fo4 | its mining record went, so it counted its class's first hold (right-click drop-off test, hold capacity shown) | it keeps the last resource it carried (an idle mining record, saved), so a right-click on an own station that takes only that resource is its Mine order there | the engine keeps the carried resource in a field of the freighter that no end of the work clears |
| a mission's freighter query (resource carried) after the work ends | Sta2Classic, Fo3, FleetOps4, Fo4 | the class's first hold | the last resource it carried | same field |
| a later Mine order without a node, on a node that gives several resources | Sta2Classic, Fo3, FleetOps4, Fo4 | the freighter preferred its class's first hold there | it prefers the last resource it carried where the node gives it | the engine keeps the carried resource on a new node that has it |
