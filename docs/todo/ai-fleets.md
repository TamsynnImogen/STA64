# Computer player fleets and strike forces, Armada II family (PR #2465)

## Follow-ups

- [ ] Formations are not modelled: a fleet's ships move as single ships to the same point, where the engines place them in formation slots by `shipType` (interim).
- [ ] A siege fleet's spotter is not cloaked on its way, where the engines cloak a spotter that can (interim).
- [ ] The engines leave a ship that is repairing another out of the defenders they send; STA64 cannot see that state on a ship and sends it (interim).
- [ ] Roots' siege fleet changes were read only for the constants; whether its hook changes anything else in the siege stages was not established.
- [x] A station's distress call sends strike forces in the engines; STA64 has no skirmish distress call yet (planner part 5, #2050). The ships' goal kind it needs is kept (`Goals::tag`). Done in planner part 5: every call sends the idle strike forces (unless the caller scouts), and the goal kind decides who answers in missions.
- [x] An explore fleet in its scouting stage sends the order again to every ship whose last order from the seat is not the scouting one; the controller forgets the order of a ship on its way to repair, so a scouting ship that starts a repair trip is sent scouting again on the next AI step and never repairs. The engines send it again only to a stopped ship. Fix: leave out ships that are retreating (`WorldView::is_retreating`), or test for an idle ship (review finding, medium). Fixed: fleets give no order to a ship on its way to repair.
- [x] The tests cover the Roots attack wait and explore order, but not the Roots siege constants (rally time, rally distance, recheck time), and the defend and siege tests run in one profile only (review finding). Done: Roots siege test, defend stages in three profiles.
- [x] The sanity soak builds its controller without the instant-action flag, so it never draws strike forces; it also asserts only the explore fleets of the four kinds. Run it through the instant-action constructor and assert strike forces and every fleet kind (review finding). Done.
- [?] Escort goals give a guard order on the escorted craft, which follows and defends it; the engines give each ship a plain go-to on the craft. Check in play whether escorts should stop defending (interim).
- [ ] Attack fleets that attack anything stood down next to an enemy yard class with most of its hull left (seen in the Roots soak before the test yard became a starbase class): check whether the sim's attack-anything target choice skips yard-like stations, and whether the original's attack fleet would take them on.
