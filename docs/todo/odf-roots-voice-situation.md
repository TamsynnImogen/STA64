# Voice combat situation refreshed as in the original (PR #2185)

## Follow-ups

- [x] Voice combat situation, Fleet Operations: reassess at once only when a unit the target choice tracks dies (best target, nearest, most shields, lowest-shield ally and the other slots), not on the death of any counted unit; needs the simulation's target slots in the view (#2112). (done: #2210, and the target tests in odf/roots-combat-voices)
- [x] Voice combat situation, Fleet Operations: count decloaking units for a speaker that sees cloaked units. (done: odf/roots-combat-voices; corrected: the sight is the speaker's own, set only by a cloak-detection special of detection class 3 on it whose technology its team has, not a team-wide sight; executable, static)
