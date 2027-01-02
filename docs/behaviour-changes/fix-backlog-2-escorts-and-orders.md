# PR #2989: Escorts, fighters, gates and special-weapon orders

## Escorts go through wormholes, and gates at the map's edge take ships in

Evidence grade per row in the last column.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A guard whose ward goes into a wormhole | A2, FO 3.x, FO 4, Roots | stayed behind and flew the whole way to the far side | takes the same gate, whatever the travel switch, and guards on from the far side; one that is through first waits there | read from the executables, static |
| the same, when the gate refuses the guard (engines off, another team's gate, in Roots a class with `percentNebulaWarn = 0`) | A2, FO 3.x, FO 4, Roots | as above | its guard order ends | read from the executables, static |
| the same, when the gate goes before the guard is through | A2, FO 3.x, FO 4, Roots | not applicable | it guards on from where it is | STA64's own rule |
| the same, when the ward turns away again or is lost | A2, FO 3.x, FO 4, Roots | not applicable | the guard turns back to its ward, or stops | STA64's own; the original's flies on into the gate |
| A guard ordered while its ward is already diving into the gate | A2, FO 3.x, FO 4, Roots | as in the first row | goes in as well | STA64's own; the original's waits until the ward is out |
| A fighter whose carrier dives into a wormhole | FO 3.x, FO 4, Roots | was sent back to its carrier over the open map | goes in after it and flies for its carrier on the far side; into a temporary transwarp gate it goes as soon as its carrier is on the way there | read from the hooks, static; the part on temporary gates is STA64's own |
| Order onto a gate at or beyond the map's edge | every game with gates | the ship's goal was moved to the edge and no longer counted as the gate: every ship stopped at the edge | a ship the gate reaches from there goes in; for any other the order ends at the edge, and no route of its own leads it there | STA64's own rule; what the originals do there is not known |
| Gate lost while ships fly to it at warp | every game with gates | could all stop in one spot | each gets a place of its own, as ships on a plain move do | STA64's own rule |
| Absent `ClosedScale`, `OpenScale` | A1 | the gate was drawn at the same size open and closed | the two built-in sizes of the engine, as in the other games | read from the executable, static |
| Which end of a pair sounds `closeSound` | A2, FO 3.x, FO 4, Roots | a gate whose partner was gone kept its note of the last ship out and took it into a new pair | a broken or newly linked pair starts afresh | STA64's own rule; the original's record of the last exit was not read |
| A player's order into a wormhole for a ship in a mission's fleet | Roots | the ship stayed in the fleet, unless it was ordered alone | the ship leaves the fleet | read from the executable, static |

## Fighters circle and defend their carrier, and guards answer who hit their ward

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

## Aimed specials shared with Armada I take an order while they recharge

The aimed specials the Armada II family shares with Armada I: a repair team, a ship copier, a stasis weapon. "Family":
Armada II, Fleet Operations 3.x and 4, Roots. Evidence grade: read from the executables and the hooks, static (their order
path asks no weapon class, so these follow the rule of every other aimed special); `regularWeaponDelay` is read
from Armada I's own executable too (static) and measured there. In Armada I and Native only the row that names them changes.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Order while recharging or short of energy | family | no order: the button was greyed (Fleet Operations 4 and Roots: enabled with the recharge fill, but without effect) | the button is enabled and the order replaces the ship's orders: the ship closes in, fires if the weapon is ready in reach, else the order is used up without a shot | the order path asks no readiness |
| Order at a target out of reach | family | refused | the ship closes in and fires | the same path |
| Order with the weapons off | family | refused | kept until they are back; another order, a stop or the loss of the target ends it | the trigger refuses and is tried again |
| Reach at a unit | family | centre to centre on the map plane | the reach of every other weapon, with both ships' radii, in three dimensions | the weapon classes share one reach test |
| `switchToAttack`, `needTarget`, `warpEnable` after the shot | family | none; the ship kept its orders | as after any special ordered at a target | the follow-up asks no weapon class |
| Research at the shot of a mission script's order, or of an order given earlier | family | not kept, so not asked | not asked | the order path asks it when the order is given |
| `regularWeaponDelay` of the specials shared with Armada I, point defence aside | Armada I, family, Native | not applied | the regular weapons wait after it fires | the rule holds for every special |

## An ordered attack pattern can be switched off again, and stock Armada II ships fly in slowly with one

Evidence grade: read from the executables, static (the command routine of stock Armada II, the same in Roots). Measured: switching a pattern off by ordering it again, in Roots; how ships with a pattern close in, in stock Armada II and Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| ordering the attack pattern a ship already has | Sta2Classic, Fo3, FleetOps4, Fo4, Native | nothing changed: once a pattern was ordered, the ship could only swap it for another | the ship drops the pattern and attacks without one, each selected ship by itself; a computer's Roots ship goes back to the pattern of its class's buffer slots. Not yet for a Fleet Operations fighter, whose cloverleaf is set again while it has a carrier | the command clears a pattern that is set already (Native follows the family) |
| ordering any pattern during a fly-by | Sta2Classic, Fo3, FleetOps4, Fo4 | the current run went on | the next fly-by run starts from where the ship is | the command resets the run |
| taking up a formation | Sta2Classic, Fo3, FleetOps4, Fo4, Native | the ordered pattern stayed | the ordered pattern is dropped (except by the order for no formation, STA64's own exception; fighters with a carrier as above) | the formation command clears it (Native follows the family) |
| closing in on a target out of reach with an ordered attack pattern | Sta2Classic | as without a pattern: at warp from the warp distance on, then at combat speed | at combat speed all the way, without warp (an unseen target is still flown to at impulse speed); the goal, the detours round obstacles and the stuck-order watch are unchanged, only fields that stop warp are no longer flown round | measured in stock Armada II; Roots, measured too, closes in as without a pattern and stays as it was |
