# PR #2167: Mission giveOrder: order forms without a unit on non-craft callers, as in the original

Evidence grade: read from the executable, static (the Roots script binding's command call for a
unit without a target, and the engine's craft class tree), with the MMM loader source of Roots
(read). Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `giveOrder(order)` and `giveOrder(order, number)` on an object that is no craft (a wormhole, a nebula, an asteroid field) or on a dying unit | Roots | the order was sent (and refused or counted by the sim) | nothing happens, nothing is counted | the engine passes the unit itself as the object through a call that acts only on a live craft |
| `giveOrder(Order.Mine, number)` | Roots | counted, no order | a mine order whose object is the unit itself: a freighter with a weapon for ships stops mining and holds without firing, any other freighter mines on, other craft ignore it | the number form passes the unit itself as the object, and the engine's mine order treats it as any live object that is no node |
