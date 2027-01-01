# PR #3016: Drones, weapon targets and the transport attack

## The drones weapon is drawn and does the original's damage

Evidence grade: read from the executable, static. The Fleet Operations engines and hooks and Roots leave the drone routines alone. Armada I has no drones weapon.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Drones: `damageBase` | A2, FO 3.x, FO 4, Roots | times `numDrones` | times a fixed factor per second, by the target's class; `numDrones` is only how many are drawn | the engine's timed damage effect |
| Drones: `damageVariance` | A2, FO 3.x, FO 4, Roots | not read | a fixed share of it is added, without a draw | as above |
| Drones: `damageThreshold`, `shieldCrewModifier`, `hullCrewModifier` | A2, FO 3.x, FO 4, Roots | not read | the crew rules of any hit; the hull is hit, never a system | as above |
| Drones: who did it | A2, FO 3.x, FO 4, Roots | the firing ship | nobody: no kill is credited, and the target does not answer the ship | as above |
| Drones sent at a target that has some already | A2, FO 3.x, FO 4, Roots | the time was prolonged | both run and hurt beside each other | each firing starts an effect of its own |
| Drones: `duration` | A2, FO 3.x, FO 4, Roots | absent: none; fractions counted | absent: the class's built-in value; whole seconds | read by the class with a non-zero default; a whole-number key |
| Drones: the picture | A2, FO 3.x, FO 4, Roots | nothing | `numDrones` models with welding beams (`workerBeeName`, `weldingBeamSprite`, `weldingBeamWidth`) | the class draws them as a rig's worker bees |
| Chain pulsar without `maxHits` | A1, A2, FO 3.x, FO 4, Roots | no jumps | the class's built-in number | a built-in non-zero default |
| Tech assimilation beam without `assimilationTime` | A2, FO 3.x, FO 4, Roots | at once | the class's built-in time | a built-in non-zero default |
| Self-destruct weapon without `timer` or `radius` | A2, FO 3.x, FO 4, Roots | at once; no radius | the class's built-in time and radius | built-in non-zero defaults |

## Which enemy a ship turns to, fires at and leaves alone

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

## The transport attack is an attack that boards

Evidence grade: read from the executables and the hooks, static, except where a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| transport attack order | Fo4 | a transport that boarded through raised shields, from where the ship stood | the ship closes in and fires, and beams parties over without firing once the shields are down and the target is in transporter range | the engine runs it as an attack |
| `ASSAULT` | Sta2Classic, Fo3, FleetOps4 | read, no effect: the capture command did nothing | the craft takes the capture command | the engine's order check |
| transport attack order for a craft without `ASSAULT` | Fo4 | taken from craft with `weldingAnimSpeed` 0 only | taken from any craft with the COMBAT type bit | the engine's order check there does not ask for `ASSAULT` |
| capture command in the palette | Fo4 | offered for craft with `weldingAnimSpeed` 0 | offered for craft with `ASSAULT` as well | the original offers it by that flag; the craft with `weldingAnimSpeed` 0 keep it until the running game is seen |
| plain attack of a craft with `ASSAULT` | Sta2Classic, Fo3, FleetOps4 | only fires | becomes a transport attack: a computer's always, a human's at medium or high special weapon autonomy | same |
| plain attack of a computer's craft with `ASSAULT` | Fo4 | only fires | becomes a transport attack, unless its special weapon autonomy is low | same |
| plain transport order that cannot start, craft with `weldingAnimSpeed` 0 | Fo4 | ended without effect | becomes a transport attack on a crewed enemy that can be commandeered | measured on a shielded target; the conditions are static |
| a transport ordered again, or after a stop | Sta2Classic, Fo3, FleetOps4, Fo4 | sent a party at once | the next party waits until it was due | the engine's timer runs on |
| target whose decommissioning has begun | Sta2Classic, Fo3, FleetOps4, Fo4 | could be transported to | nobody beams over | the engine's transport check |
| transport attack on an ally or an own ship | Fo4 | transported crew | refused | the command is for enemies |
