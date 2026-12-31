# Roots keys: lifetimes, loss costs and immortality (#2183)

## Needs your check

- [?] FO profiles: does an assimilation or conversion by a special weapon charge the `destroyed*Cost`? STA64 charges nothing. (#2948)

## Follow-ups

- [x] Map-placed nebula expiry (every profile; dormant in shipped data): a nebula whose `lifeTimer` is above 0 is deleted when the timer runs out, 0 is permanent; a test with one nebula of a few seconds. Continues `map-objects-visible.md` (the map nebula `lifeTimer` item). (build-ready: every engine, executable, static) (done: odf/roots-nebula)
- [x] Shield remodulation and the invincible flag (Armada II family): while the timed invincibility holds, script hull decreases and nebula damage are dropped too, and when it ends the object's invincible state is cleared, so a class- or script-invincible object loses it. Test: a class-invincible pod remodulated, then expired, takes damage. (build-ready: executable and hooks, static) (done: #2205, `Sim::end_remodulation` and `Specials::invincible`)
- [x] `destroyed*Cost` cost factor m (#1993): unchanged, see `odf-m2-combat-economy.md` (the scaling item). (the difficulty handicaps are applied in PR #2481; what remains, the match options and the other payouts, moved to `docs/todo/odf-ai-handicaps.md`)
- [ ] Armada I utritium balls: the ball rule (expire at the timer hidden or visible, 0 or absent on the first update) is applied in the Armada II family only; check the Armada I ball update before extending it (Armada I keeps hidden balls and area-cannon balls on their timers).
