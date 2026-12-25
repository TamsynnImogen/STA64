# PR #2720: The computer switches point defence on as the original does

Until now the computer player of STA64 followed a rule of its own for point defence, in every game. In the originals it is one of the specials a craft chooses for itself, and STA64 now has it there too.

Evidence grade: read from the executables and the hooks, static; no hook changes the laser's choice. Measured in Roots, on a computer player's and a player's craft with high special weapon autonomy: a free ordnance defence comes on by itself with no enemy near, and the craft then never uses its other special, whichever comes first in its class. The rest is not measured. Native keeps STA64's own rule and loses only the switching off.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| When the computer switches a `special` point defence laser on | Sta2Classic, Fo3, FleetOps4, Fo4 | On a registered enemy hit, with twice the cost in the pool | On a registered enemy hit in the last second with at least three allies near and the cost in the pool, when the draw makes it the best special of the craft and its team's turn has come | The original's choice |
| The same | Sta1Classic | As above | With at least three allies near: after such a hit, or else by half the summed `attackPower` of the enemies near | As above; Armada I has a score of its own |
| When the computer switches it off | all | After three quiet seconds | Never; the empty special energy does | The original's choice stops at a special that is on. Native follows it |
| Other specials of a craft whose point defence is on | Sta1Classic | Chosen all the same | None | As above; the Armada II family had this already |
| A player's craft with medium or high special weapon autonomy | Sta2Classic, Fo3, FleetOps4, Fo4 | Never switches point defence on | Switches it on by the same rules | The original asks the autonomy, not who owns the craft |
| A player's craft sent out to attack anything it meets | Sta1Classic | Never switches point defence on | Switches it on by the same rules | It already chooses its other specials there |
| When a craft with high special weapon autonomy may choose any special, outside an attack; players' and computer players' craft alike | Sta2Classic, Fo3, FleetOps4, Fo4 | Only with an enemy within 750 | Standing, following or hunting: always. On a move or a guard: only within 750 of the end of its course | The original's 750 is the way still to go. Read from the executable, static, for all four games: these routines are the same in every executable, and the hooks of Fleet Operations 4 and Roots patch none of them. The hook of Fleet Operations 3.x is packed and not read, so there it is assumed. Measured in Roots only, and only that a standing craft chooses with no enemy near; the part about moves and guards is not measured |
| An `OrdnanceDefenseWeapon` with a `specialEnergyCost` | Fo3, FleetOps4, Fo4 | The computer switched it on as a laser | Left to orders | Its score asks for a target, which it never gets |
| An `OrdnanceDefenseWeapon` without one | Fo4 | As above | On as soon as the craft may choose, hit or not; the craft then chooses no other special | Roots gives it the full score |
| The same | Fo3, FleetOps4 | As above | Left to orders | Its score asks for a target |
