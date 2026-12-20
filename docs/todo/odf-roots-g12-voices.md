# Combat voices and nebula warnings per game (PR #2210)

## Needs your check

- [?] Roots and Fleet Operations 4: which unit of a combat situation a tie between equal candidates keeps an eye on (the engine's spatial-grid walk; STA64 takes its unit order), and whether a death outside those units really leaves the combat variant as it was until the next assessment; bench checklist #1772.
- [?] Roots: a builder whose class sets `percentNebulaWarn = 0` keeps its race icon at a full queue, others lose it, compared with a frame of the original; bench checklist #1772.

## Follow-ups

- [x] `eventAcknowledge`, Armada II family: an order that switches off a toggled weapon other than a point defence says the attack line when `attackSpeech` is on; wire the voice to the toggles' on state once the simulation's toggle-off orders expose it; #2209 adds an on/off state for button-style resource weapons, so re-check the gap when it merges (#2112). (done: #2325, the line follows the special's on state of every ordered unit)
- [ ] `insufficientOfficersEvent`, FO 4 and Roots: a build order refused at queue time for a producer whose race pays on queue says no line; the hooks say the race's event there (or the dilithium, crew or resource line first, in the hooks' order) (#2112).
- [x] `insufficientOfficersEvent`, FO 4 and Roots: a replacement weapon refused for its officers or resources says no line; the hooks say the matching refusal line (#2319). (build-ready: Fo4: a replacement weapon refused at its activation says, at the weapon's owner, the line of the first shortage in the order dilithium, officers (the race's `insufficientOfficersEvent`), crew, latinum, metal, biomatter; nothing is charged. Needs a sim refusal event with the reason. Read from the Roots hook, static; FleetOps4 not read) (done: #2325)
- [ ] `eventMoveFleeCombat`, `eventRepairCombat`: the engine's further target-validity tests and its per-team filter on the enemy slots of a combat situation are not repeated (#2112). (build-ready: Fo3, FleetOps4, Fo4: the enemy slots skip a derelict unless the speaker searches and destroys or its race is exempt, a unit a mission bars as a target for the team, a planet unless the class may attack planets, a non-planet when it may attack only planets, a unit off the map, and one in a targeting-disabling nebula the speaker is not in; a second set of the three enemy slots skips units marked invalid as a target for the team (marked by the invalidating ordnance, an active transporter, colony and commando pods of a computer seat, and the hooks' invalid-as-target classes); every slot's death reassesses at once; the count is not affected. Read from the executable and hooks, static)
- [ ] `crewRedStatus`: the computer player's idle repair at the red tier (AI lane, #916).
