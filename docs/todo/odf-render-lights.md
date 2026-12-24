# Lights follow each game: aura wave lights, Armada I nebula lights, special ordnance lights (odf/render-lights)

## Needs your check

- [?] Aura wave lights (Stock look, Armada II family): a craft inside an allied weapon enhancer's reach shows a band of the enhancer's colour running along its length; one inside a sensor scrambler's reach a band running up it. Bench (#1772): one enhancer and one scrambler on stock Armada II craft, the band's direction, width, speed and brightness against the original; whether the light stays for a moment after the craft leaves the reach.
- [?] Roots combined light: a craft that both auras reach shows one band in the combined colour from `ART_CFG.h`. Bench (#1772): the same pair in Roots, with and without `USE_ROACOMBI_LIGHT`.
- [?] Armada I nebulae: with the stock `RTS_CFG.h` no nebula lights a hull any more. Bench (#1772): a ship parked in an Armada I nebula, lit or not.

## Follow-ups

- [ ] Wave lights not drawn yet: the speed enhancer's and the psionic insanity's (both read from the executable, static; the same wave routine with their own shape and fixed colour), and the enhanced-cloak light: one shared white light of a small fixed radius on each craft whose cloak-enhancer timer runs, for every viewer who sees the craft (Armada II family). The view already lists those craft (`WorldView.a1_specials.cloak_enhanced`); it does not list the craft the other two reach (#1954).
- [ ] Wave lights: the original keeps an enhanced craft's light for a short time after the aura's last refresh; STA64 lights it exactly while the aura reaches it (INTERIM) (#1954).
- [x] Wave lights: the shader works in each part's own mesh space as the engine does per node, but lights per pixel where the engine lit vertices, and only the Stock look draws them (the Refit look draws none) (#1954). (accepted: Per-pixel vs per-vertex lighting and Stock look only)
- [ ] Wave lights: a mod flag for an enhancer colour per weapon, instead of one colour for the whole run, could follow if a mod asks for one (#1954).
- [ ] Wave lights: Drive the wave lights' `t` by real time since start (running on while paused and unaffected by game speed) instead of the game animation clock. (fix: The wave light's clock is the engine's wall clock (real milliseconds since start), not the game clock: the wave keeps moving while the game is paused and does not follow the game speed. STA64 uses its game animation clock, which stops while paused. Armada I has no wave lights; read from the executable, static)
- [x] Armada I nebula light: a nebula whose `one_in_n_chance_of_light_source` is 0 or below, with the switch on, makes the original divide by zero; STA64 gives it its light (#1785). (accepted: Original divides by zero so STA64 choice is harmless)
- [ ] Still without their `lightColor` light: mines, the nebula creator, the repulsion wave and two more special-weapon shot types (Armada II family), and two Armada I special shot types. No shipped FO or Roots ordnance is affected.
- [ ] Armada I: read how its out-of-sight pass uses `ghostAmbient`, `ghostDiffuse` and `ghostSpecular`; STA64 draws its last-seen copies by the Armada II rule. (Planet copies keep their measured brightness.) (#2054)
- [x] Wave lights: a wave-lit unit's slot takes the wave clock every frame, so the whole shared fade buffer is uploaded every frame while any wave light is drawn; sending the clock once (a uniform) would keep the buffer still (review nit, #2066). (accepted: Performance nit)
