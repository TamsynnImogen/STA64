# Roots keys: lifetimes, loss costs and immortality (#2183)

## Needs your check

- [?] Bench (#1772): a map-placed nebula with `lifeTimer` above 0: is it removed cleanly when the timer runs out, or does the game crash?
- [?] Bench (#1772): under a Fleet Operations hook, does a craft that cannot die (`CraftCannotDie`) in a black-hole core pay its destroyed cost again on every update? STA64 charges nothing there: such a unit cannot fall in at all.
- [?] Bench (#1772): is an ion storm with `lifeTimer` 0 visible at all before it ends?
- [?] Bench (#1772): does an assimilation or conversion (owner change by a special) reach the hooks' destroy routine and charge the destroyed cost? Not traced; STA64 charges nothing.
- [?] A ball a special weapon made goes when the weapon's field effect ends (`specials/stock.rs`), a ball of any other origin in its `lifeTimer`-th update (`start_effects.rs`); the two may differ by one tick. Bench (#1772): the tick a special-made ball goes after it appears, against its `lifeTimer`.
- [?] Bench (#1772): in Roots, do the visible utritium balls (a warp-in visual, a drone-end visual, an ion-storm effect) vanish on time in game?

## Follow-ups

- [x] Map-placed nebula expiry (every profile; dormant in shipped data): a nebula whose `lifeTimer` is above 0 is deleted when the timer runs out, 0 is permanent; a test with one nebula of a few seconds. Continues `map-objects-visible.md` (the map nebula `lifeTimer` item). (build-ready: every engine, executable, static) (done: odf/roots-nebula)
- [x] Shield remodulation and the invincible flag (Armada II family): while the timed invincibility holds, script hull decreases and nebula damage are dropped too, and when it ends the object's invincible state is cleared, so a class- or script-invincible object loses it. Test: a class-invincible pod remodulated, then expired, takes damage. (build-ready: executable and hooks, static) (done: #2205, `Sim::end_remodulation` and `Specials::invincible`)
- [x] `destroyed*Cost` cost factor m (#1993): unchanged, see `odf-m2-combat-economy.md` (the scaling item). (the difficulty handicaps are applied in PR #PR_NUM; what remains, the match options and the other payouts, moved to `docs/todo/odf-ai-handicaps.md`)
- [ ] A utritium ball that no special weapon made (placed on the map, a start helper, a script's) now expires by its class timer, but its mission `timeLeft` still reads the class's `lifeTimer` and a write is counted; read and write the live expiry row instead. Continues `mission-r3-part2.md` (the `timeLeft` item).
- [ ] Armada I utritium balls: the ball rule (expire at the timer hidden or visible, 0 or absent on the first update) is applied in the Armada II family only; check the Armada I ball update before extending it (Armada I keeps hidden balls and area-cannon balls on their timers).
- [ ] Utritium ball weapons: a ball fires its own weapons every update while it lives (out of this change; see `later-odf-keys-with-no-effect-and-keys-wrongly-called-dead.md`, the `damageValue` item), which the visible Roots ion-storm effect ball needs to do anything.
