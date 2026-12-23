# PR #2544: aiName: the computer player's red-alert idle pursuit

Evidence grade: read from the executable, static (stock Armada II and the Roots engine; the Fleet Operations 3.x and 4.0 hooks leave the routine as stock); not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `aiName` craft routine, computer seat at red | Sta2Classic, Fo3, FleetOps4, Fo4 | an idle computer craft fired at enemies in weapon range and moved only through the idle assist | it takes an attack order on the enemy its idle pick holds within its scan range, else on the live enemy that hit it in the last second (miners, colony ships, `canAttack = 0`, yellow, green and an integration half excepted) | the craft controller's idle routine has this branch for every seat the engine counts as a computer player, before the assist |
| same, cloaked craft | Fo4 | a cloaked computer craft took no part | it pursues too | Roots' engine removed the cloak test from the branch |
| same, `scout` class outside missions | Fo4 | a scout-flagged computer craft that was not sent scouting stayed | it pursues | Roots' engine sends a craft that drew no scouting on into the branch; stock and the 3.x and 4.0 hooks end the routine there |
| same, movement autonomy | Fo4 | a computer craft at medium or low movement autonomy never answered an attacker (the assist needs high) | it answers through the pursuit | the branch reads no autonomy |
| same, STA64's own seat kinds | Sta2Classic, Fo3, FleetOps4, Fo4 | a skirmish or scene seat set to Idle or MCP, a computer seat turned idle by "Disable AI", and every bench scene seat: their idle craft at red only fired at enemies in weapon range | they pursue like a computer player's craft | STA64 counts every idle seat as a computer seat (`Sim::computer_seat`), as its other computer-seat rules do; the original has no such seat (its computer flag comes from the start location's kind and the script's switch), so whether these seats should pursue is open (todo) |
| content digest | all | a class's `scout` key was not digested | digested when set | the sim now reads it in every Armada II family profile |
