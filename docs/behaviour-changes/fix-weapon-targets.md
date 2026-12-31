# PR #0: Which enemy a ship turns to, fires at and leaves alone

Evidence grade: read from the executables and the Fleet Operations hooks, static; not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| idle craft and its best target (`attackPower`) | Sta2Classic, Fo3, FleetOps4 | keeps its heading | turns to that enemy where it stands, also out of weapon reach; not at green alert, not while it still moves or its group is under way | the original's idle routine turns the craft |
| `forceInvalidateTarget` on an ordered special | Sta2Classic, Fo3, FleetOps4, Fo4 | marks its target when the cast takes | marks it as soon as the cast is tried, also when no shot leaves | the original marks after every try |
| an idle craft's own attack on an enemy that gets marked | Sta2Classic, Fo3, FleetOps4, Fo4 | stays on it and holds its fire | goes over to another enemy, if there is one; an ordered attack stays | the original's idle craft picks again on every update |
| an idle craft's answer to a marked attacker | Sta2Classic, Fo3, FleetOps4, Fo4 | attacks it without a shot | one volley goes out first, and it stays on that enemy | the answer is an attack order in the original, and an order clears the mark |
| a holding or tractor beam held on a craft | Sta2Classic, Fo3, FleetOps4, Fo4 | the beam's owner is noted as the attacker at its start only | noted on every update: the craft and its idle allies answer it, and a death without a named killer falls to it | the held beam hits on every update in the original |
| `invalidAsTarget` and an ordered attack | Fo3, FleetOps4, Fo4 | fires until the target is gone | one volley for each order; in Roots an attack ordered again right after a hit goes on | the hooks mark such a class for every side whenever the marks are cleared |
| regular weapons while closing in to use an ordered special | Fo4 | fire at the special's target first | fire at the craft's own best target until the special is in reach | the Roots engine picks that target on the way |
| a stock computer player's target rule beside an ordered special | Sta2Classic | asks the seat's set-up | asks the AI team flag, which a mission script can set | the original asks the flag |
| a freighter on its Mine attack | Fo4 | fires at another enemy in reach when its target refuses the shot | does not | the freighter's controller fires no regular weapon by itself |
