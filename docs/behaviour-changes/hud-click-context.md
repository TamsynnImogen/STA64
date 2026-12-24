# PR #2654: Right clicks and shortage lines ask what the simulation asks

Evidence grade: read from the executable and the Fleet Operations hooks, static; not measured unless a row says so.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Right click and its cursor on a unit that shows another owner (disguise, hologram) | Sta2Classic | Asked the real owner, so the attack cursor gave a disguised ship away | Asks the shown owner | The engine's click test asks the shown owner. Fleet Operations and Roots already did so here |
| Right click on the player's own ship or an ally's that shows an enemy | Sta2Classic | A move, or a repair | An attack | The same test: nothing asks for the real owner first. Fleet Operations and Roots already did so here |
| Right click and armed Mine with a freighter whose `weaponIndexForShips` names a weapon | Sta2Classic, Fo3, FleetOps4, Fo4 | Offered by the real owner | Offered by the shown owner | The engine's freighter asks the same question |
| Armed Attack command on an ally's or a neutral's unit | Sta2Classic, Fo3, FleetOps4, Fo4 | Refused, so its cursor also told a disguised enemy from an ally | Taken, whoever owns it; a planet only with a craft that has `canAttackPlanets` on | The engine's attack mode asks no relation |
| Regular weapons under an attack order on an own or allied unit, or on an enemy that shows the player's colours; a mission script's order too | Sta2Classic, Fo3, FleetOps4, Fo4 | The ship closed in and never fired, unless the weapon had `targetAlliedCraft` (and `targetAlliedBuildings` for a station) | It fires | Regular fire at the ordered target does not ask those keys. An own ship measured in stock Armada II |
| An attack, ordered or picked by the craft itself, on a unit that is captured or comes to show another owner | Sta2Classic, Fo3, FleetOps4, Fo4 | The order stayed; the ships followed the target and mostly held their fire | It ends when the attacker now sees the shown owner otherwise (enemy, neutral, ally); a target taken by another enemy stays | The engine compares the two at every step of an attack. Planets and changed alliances already did so here |
| A freighter's weapon for ships on a unit that shows another owner | Sta2Classic, Fo3, FleetOps4, Fo4 | Judged by the real owner: an own ship showing an enemy was followed, never mined | Judged by the shown owner | The weapon's test asks the shown owner |
| Right click on a trading station: whose race must be allowed to trade | all | The race of the ship's and the station's class | The race each unit has now, as the trade itself asks | After a change of race the cursor offered a trade that was refused, or the reverse |
| "Short of" in a build button's tooltip | Sta2Classic, Fo3, FleetOps4, Fo4 | All resources, then crew, then officers | Dilithium, officers, crew, then latinum, metal, biomatter | The order the start itself tests; the button and a refused start now name the same thing |
