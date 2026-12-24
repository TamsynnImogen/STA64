# PR #2654: Right clicks and shortage lines ask what the simulation asks

Evidence grade: read from the executable and the Fleet Operations hooks, static; not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Right click and its cursor on a unit that shows another owner (disguise, hologram) | Sta2Classic | Asked the real owner, so the attack cursor gave a disguised ship away | Asks the shown owner | The engine's click test asks the shown owner. Fleet Operations and Roots already did so here |
| Right click on the player's own ship or an ally's that shows an enemy | Sta2Classic | A move, or a repair | An attack | The same test: nothing asks for the real owner first. Fleet Operations and Roots already did so here |
| Right click and armed Mine with a freighter whose `weaponIndexForShips` names a weapon | Sta2Classic, Fo3, FleetOps4, Fo4 | Offered by the real owner | Offered by the shown owner | The engine's freighter asks the same question |
| Armed Attack command on an ally's or a neutral's unit | Sta2Classic, Fo3, FleetOps4, Fo4 | Refused, so its cursor also told a disguised enemy from an ally | Taken, whoever owns it; a planet only with a craft that has `canAttackPlanets` on | The engine's attack mode asks no relation |
| Right click on a trading station: whose race must be allowed to trade | all | The race of the ship's and the station's class | The race each unit has now, as the trade itself asks | After a change of race the cursor offered a trade that was refused, or the reverse |
| "Short of" in a build button's tooltip | Sta2Classic, Fo3, FleetOps4, Fo4 | All resources, then crew, then officers | Dilithium, officers, crew, then latinum, metal, biomatter | The order the start itself tests; the button and a refused start now name the same thing |
