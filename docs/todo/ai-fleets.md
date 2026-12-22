# Computer player fleets and strike forces, Armada II family (PR #2465)

## Follow-ups

- [ ] Formations are not modelled: a fleet's ships move as single ships to the same point, where the engines place them in formation slots by `shipType` (interim).
- [ ] A siege fleet's spotter is not cloaked on its way, where the engines cloak a spotter that can (interim).
- [ ] How the engines draw the direction of a defend fleet's random point was not read; STA64 draws it uniformly within the region (interim).
- [ ] The engines walk their top goals in their own list order; STA64 walks the kept goals kind by kind, best first, when it sends strike forces (interim).
- [ ] A carried-out goal's destination is kept on the map and its height within the combat band; a strike force's destination is the goal's cell centre as the engines give it, and on maps whose depth is no whole number of goal cells that point can lie past the edge, where the sim clamps the move and a fleet may wait longer before it attacks (bug-compatible, check in play).
- [ ] The engines leave a ship that is repairing another out of the defenders they send; STA64 cannot see that state on a ship and sends it (interim).
- [ ] Roots' siege fleet changes were read only for the constants; whether its hook changes anything else in the siege stages was not established.
- [ ] A station's distress call sends strike forces in the engines; STA64 has no skirmish distress call yet (planner part 5, #2050). The ships' goal kind it needs is kept (`Goals::tag`).
- [ ] A fleet is under attack only through the sim's hit events; damage without a hit event (a special weapon's drain, a collision) does not count (interim).
- [ ] An explore fleet counts a failed exploration when the sim's stuck-order watch gives up a ship's move; the engines count one where the path search finds no way. A ship that is slow but not stuck counts nothing (interim).
- [?] Fleets keep running while a mission has the seat's strategy switched off, as the engines run every fleet each step; check against a campaign mission that switches a computer team off mid-attack.
