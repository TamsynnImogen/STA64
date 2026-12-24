# ODF: race colour keys, shield-inversion drain, Roots pulse interval (#2471)

## Needs your check

- [?] Shield inversion (bench, #1772): against a target with few shields left, the uncovered tick drains nothing and the last shield points stay on the target (read from the executables, static; Roots and the hooks run the same routine). Does the beam then end (as in STA64), or only skip that tick's transfer?
- [?] Roots affector pulse ring (bench, #1772): the ring beats an eighth of a second sooner than `timeBetween` (read from the executable, static).

## Follow-ups

- [x] Race colour keys (`empty`, `borg`, `dominion`, `federation`, `klingon`, `romulan`): followed by `odf/race-colours` (#2526) for hulls and the construction effect in scripted missions, through each profile's own table (Fleet Operations hooks and Roots traced there); the bench frame and the open points are in docs/todo/odf-race-colours.md.
- [ ] `speedModifier` bounds: STA64 clamps a speed factor to 1 to 10 (the original has no such bound as far as read); a mod value between 0 and 1 is raised to 1. Shipped Roots data stays inside; lift the lower bound if a mod needs it.
- [?] Shield inversion end of beam: the static read says the uncovered tick drains nothing; whether the original then ends the beam or only skips that tick's transfer is not separated in the notes, so STA64 ends it (the bench line above decides). (review of #2471)
- [x] Race colour reasoning: re-checked; the race constructor copies the entry's colour (not its index) and nothing else reads it besides the colour query and its inline copy in the object draw (read from the executable, static). (review of #2471)
