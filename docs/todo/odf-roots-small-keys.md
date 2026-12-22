# ODF: race colour keys, shield-inversion drain, Roots pulse interval (#2471)

## Needs your check

- [?] Shield inversion (bench, #1772): against a target with few shields left, the beam ends on the tick that cannot be covered and the last shield points stay on the target (read from the executables, static; Roots and the hooks run the same routine).
- [?] Roots affector pulse ring (bench, #1772): the ring beats an eighth of a second sooner than `timeBetween` (read from the executable, static).

## Follow-ups

- [ ] Race colour keys (`empty`, `borg`, `dominion`, `federation`, `klingon`, `romulan`): each race stores the entry of the team colour table named like itself; the only reader is the object colour query, which in a scripted mission (not in a skirmish or multiplayer match) gives an object that has a race its race's colour and any other object its team's colour (read from the executable, static; Fleet Operations hooks and Roots not traced). STA64 draws mission hulls and marks by seat. The lobby and debriefing lookups of the table by name take a seat's chosen colour name, not a race (so they are not race colours). Needs: a per-unit race colour in the hull and mark colour paths (`render/units.rs`, strategic marks, radar), and a bench frame of a mission to confirm before the keys can be graded `yes`.
- [ ] `speedModifier` bounds: STA64 clamps a speed factor to 1 to 10 (the original has no such bound as far as read); a mod value between 0 and 1 is raised to 1. Shipped Roots data stays inside; lift the lower bound if a mod needs it.
- [?] Shield inversion end of beam: the static read says the uncovered tick drains nothing; whether the original then ends the beam or only skips that tick's transfer is not separated in the notes, so STA64 ends it (the bench line above decides). (review of #2471)
- [?] Race colour reasoning: that the object colour query is the race colour's only reader rests on a trace beyond the first notes (which list a race constructor lookup as a consumer); re-check the constructor's use of the stored index before the keys are graded. (review of #2471)
