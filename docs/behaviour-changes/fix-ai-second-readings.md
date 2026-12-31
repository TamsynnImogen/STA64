# PR #000: Computer fleets call their ships off the way to a repair yard

Armada II family. Evidence grade for every row unless it says otherwise: read from the executables and hooks, static (two readers).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A computer fleet's orders (gathering, moving in, attacking, a siege's targets) and a ship of the fleet on its way to a repair yard | A2, FO3, FO4, Roots | the ship was left out of every order and went on to the yard | it gets the orders like the others, leaves the yard's line and stays in the fleet | the engines give a fleet's orders to every ship the fleet lists |
| A computer fleet's orders and a ship of the fleet that warps to its base for want of a yard | FO3, FO4, Roots | the ship was left out of every order while it flew there | it gets the orders like the others and turns round; it carries no mark, so it may warp to its base again | the engines give a fleet's orders to every ship the fleet lists; whether they mark this trip was not read (docs/todo) |
| The order to go after the attacker of a fleet's ship, and a ship on its way to repair | A2 | left out | sent like the others | stock leaves out only a repair ship at work; the hooks and Roots leave the ship out, as before |
| A computer player's ship that left for a yard by itself (`retreatStrength`, `crewRetreatRatio`, `crewRedStatus`) and was called off by an order | A2, FO3, FO4, Roots | left for the yard again with the next hit, or when idle | does not leave a second time and takes no new goal, until it has left a yard after a repair, changed sides or a script cleared its special-forces flag | the engines' repair routine marks the craft |
| Such a ship once its fleet has ended (its attack is over, or only such ships are left in it), or in no fleet, with nothing to do | A2, FO3, FO4, Roots | did not occur | taken out of the fleet and ordered to a yard, which ends the mark | STA64's own, an accepted difference (docs/DIFFERENCES.md): the engines leave it standing |
| An idle station of a computer player that is special forces | A2 (the station class that chooses while idle), FO3, FO4, Roots | chose no special weapon | chooses like the other idle stations; with an attack under way the tests are as before | the idle routine asks neither the autonomy nor the flag |
