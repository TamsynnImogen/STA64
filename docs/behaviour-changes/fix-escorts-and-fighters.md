# PR #0001: Fighters circle and defend their carrier, and guards answer who hit their ward

Evidence grade per row in the last column. Fighters here are craft of the fighter class that name the fighter
controller and have a carrier.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Idle fighter | FO 3.x, FO 4, Roots | stood where it was until it was farther than `operationRange` from its carrier | circles its carrier in a cloverleaf and comes along with it | read from the hooks, static |
| The enemy its carrier fights | FO 3.x, FO 4, Roots | not looked at | attacked once it is within `operationRange` of the carrier; the fight ends with the carrier's, not when the enemy gets out of that range | read from the hooks, static; whom the carrier fights (whom it attacks or aims at, else who hit it in the last second) stands in for the engine's record |
| The carrier takes on another enemy | FO 3.x, FO 4, Roots | not looked at | Roots: the fighter goes over to it; FO 3.x and FO 4: it ends its fight first | read from the hooks, static |
| Fire and fights of its own | FO 3.x, FO 4 | fired and joined fights nearby as any idle craft does | none | read from the hooks, static |
| Fights of its own | Roots | joined fights nearby | none; the idle shot while the carrier is not at green stays | read from the hooks and the executable, static |
| Orders of the player to such a fighter, a repair trip included | FO 3.x, FO 4, Roots | carried out | dropped while its carrier fights nobody, one into a wormhole excepted; it leaves a group it was ordered to fly in, and the others go on | read from the hooks, static |
| Fighter that loses its carrier | FO 3.x, FO 4, Roots | flew on to where the carrier was; an attack pattern set on it was dropped | stops circling, once; a fight it is in and every later order and attack pattern stay | STA64's own rule |
| Whom a guard answers | A2, FO 3.x, FO 4, Roots | the nearest enemy that aimed at its ward | who hit the ward last | read from the executable, static |
| Guard ahead of its place beside a ward on its way | A2, FO 3.x, FO 4, Roots | flew at its own speed | slowed to a share of the ward's speed, as a follower in a formation is | that the ward's speed counts: read from the executable, static; the share is the one STA64 uses for followers |
| Guard held off its place by a stopped object | A2, FO 3.x, FO 4, Roots | it presses toward it, and the stuck-order watch can end that with a notice | after 20 s without headway it rests, and flies on once its place is free | STA64's own rule |
