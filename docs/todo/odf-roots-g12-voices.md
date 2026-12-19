# Combat voices and nebula warnings per game (PR #2210)

## Needs your check

- [?] Roots and Fleet Operations 4: which unit of a combat situation a tie between equal candidates keeps an eye on (the engine's spatial-grid walk; STA64 takes its unit order), and whether a death outside those units really leaves the combat variant as it was until the next assessment; bench checklist #1772.
- [?] Roots: a builder whose class sets `percentNebulaWarn = 0` keeps its race icon at a full queue, others lose it, compared with a frame of the original; bench checklist #1772.

## Follow-ups

- [ ] `eventAcknowledge`, Armada II family: an order that switches off a toggled weapon other than a point defence says the attack line when `attackSpeech` is on; wire the voice to the toggles' on state once the simulation's toggle-off orders expose it; #2209 adds an on/off state for button-style resource weapons, so re-check the gap when it merges (#2112).
- [ ] `insufficientOfficersEvent`, FO 4 and Roots: a build order refused at queue time for a producer whose race pays on queue says no line; the hooks say the race's event there (or the dilithium, crew or resource line first, in the hooks' order) (#2112).
- [ ] `insufficientOfficersEvent`, FO 4 and Roots: a replacement weapon refused for its officers or resources says no line; the hooks say the matching refusal line (#2112).
- [ ] `eventMoveFleeCombat`, `eventRepairCombat`: the engine's further target-validity tests and its per-team filter on the enemy slots of a combat situation are not repeated (the filter's meaning is not established) (#2112).
- [ ] `crewRedStatus`: the computer player's idle repair at the red tier (AI lane, #916).
