# PR #2650: A mission's own freighters choose nodes like a computer player's

Evidence grade: read from the executable, static (the owner's AI-team flag, the same question in stock Armada II, Fleet Operations 3.x and 4.0 and Roots); not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Which freighters choose their node as a computer player's (`cfgFREIGHTERS_PER_MOON`, `freighterSize`, trickle and threat penalties, the team's resource priority, nodes the team has not seen) | Sta2Classic, Fo3, FleetOps4, Fo4 | Those of a skirmish computer player only; a mission's own computer side chose as a human | Those of every seat whose AI-team flag is set: a mission's own computer sides too | The engines ask that one flag of the freighter's owner |
| The same after a mission script switched the flag (`SetIsAITeam`, `Player.isAI`) | Sta2Classic, Fo3, FleetOps4, Fo4 | The switch had no effect on freighters' node choice | The switch decides, in both directions | The scripts write the flag the engines ask |
| A freighter that finds no node | Sta2Classic, Fo3, FleetOps4, Fo4 | On a mission's own computer side its work ended (Roots: except a class with the back-to-work marker) | It waits and looks again on every update | The engines' stop handler asks the same flag |
| A freighter that docks to unload, or is ordered to mine at a transfer station | Sta2Classic, Fo3, FleetOps4, Fo4 | On a mission's own computer side it kept its node at the dock and dropped it on the order | It drops its node at the dock and picks from there; on the order it keeps it | The engines ask the same flag |
