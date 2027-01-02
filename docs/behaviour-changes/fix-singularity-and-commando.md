# PR #3065: The quantum singularity's ship comes out of its gate, and the commando team rests, falls and tumbles as in the originals

Evidence grade: read from the executable, static (stock Armada II and Roots for the singularity, Armada I and stock
Armada II for the commando team); Fleet Operations 3.x and 4 are taken from stock Armada II.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `shipID` | Sta2Classic, Fo3, FleetOps4, Fo4 | the ship stood beside the gate at once | it is built inside the gate and flies out northward once the gate is open | the original puts it into the gate |
| `shipID`, whose enemy it is | Sta2Classic, Fo3, FleetOps4, Fo4 | it attacked; no unit took it for an enemy | it and every unit of another class are enemies, also after a capture; its own class is left alone | the original marks it hostile to every other class |
| `shipID`, what it does once out | Sta2Classic, Fo3, FleetOps4, Fo4 | it hunted the nearest unit across the whole map | it stays by the gate, fires at enemies in its own reach, and then goes after them and after who hits it (in Roots it only fires), as an idle ship of a player does | the original gives it no order, and its controller treats a craft of no team as it does a player's idle one |
| a hit by or on a unit hostile to every other class | Sta2Classic, Fo3, FleetOps4, Fo4 | did not count as an enemy's hit | counts, so a ship on yellow alert answers it | the original asks the two units, not their owners |
| quantum singularity gate | Sta2Classic, Fo3, FleetOps4, Fo4 | gone after ten seconds, with no animation | opens, lets its ship out, closes, and goes if its class sets `expireOnClose`; no player's craft may enter | it is an ordinary gate in the originals, its own partner, of no team |
| `minRadius`, `maxRadius`, `deltaRadius`, `numSections` | Sta2Classic, Fo3, FleetOps4, Fo4 | a spot 30 clear of every unit's collision radius and 100 inside the map | a spot where the gate's model box passes the placement test, inside `MAP_EDGE_BUFFER` | the original asks the gate class's own placement test |
| quantum singularity's ordnance | Sta2Classic, Fo3, FleetOps4, Fo4 | not drawn | drawn from the caster to the gate | the original launches it at the gate |
| no clear spot | Sta2Classic, Fo3, FleetOps4 | the shot was not spent | energy and reload are spent, nothing opens | the original pays after the search, whatever it found; Roots stops before it pays and keeps the old behaviour |
| commando team in flight | Sta1Classic | a plain bolt | its `shotGeometry` model (Stock look) | Armada I draws the team's own model |
| commando team without `ignoreShield` at a raised shield | all but Native | flew on to the node inside | ends at the shield (Stock look) | the original's shot stops at the shield |
| `stayDuration` | all | moved with its target, on the selection sphere toward the shooter | rests where its flight ended, then falls from that place on the target | the original only counts the time while it rests, and sets the place once as the fall begins |
| `rotationRate` | all | the same pitch step every update | every update's step is `rotationRate` larger than the last | the original adds up the angle and turns the model by the sum each time |
