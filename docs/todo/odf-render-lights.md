# Lights follow each game: aura wave lights, Armada I nebula lights, special ordnance lights (odf/render-lights)

## Needs your check

- [?] Aura wave lights (Stock look, Armada II family): a craft inside an allied weapon enhancer's reach shows a band of the enhancer's colour running along its length; one inside a sensor scrambler's reach a band running up it. Bench (#1772): one enhancer and one scrambler on stock Armada II craft, the band's direction, width, speed and brightness against the original; whether the light stays for a moment after the craft leaves the reach.
- [?] Roots combined light: a craft that both auras reach shows one band in the combined colour from `ART_CFG.h`. Bench (#1772): the same pair in Roots, with and without `USE_ROACOMBI_LIGHT`.
- [?] Armada I nebulae: with the stock `RTS_CFG.h` no nebula lights a hull any more. Bench (#1772): a ship parked in an Armada I nebula, lit or not.

## Follow-ups

- [ ] Wave lights not drawn yet: the speed enhancer's and the psionic insanity's (both read from the executable, static; the same wave routine with their own shape and fixed colour), and the cloak enhancer's (see `cloak-presentation.md`). STA64 does not expose which craft those effects reach to the renderer yet (#1954).
- [ ] Wave lights: the original keeps an enhanced craft's light for a short time after the aura's last refresh; STA64 lights it exactly while the aura reaches it (INTERIM) (#1954).
- [x] Wave lights: the shader works in each part's own mesh space as the engine does per node, but lights per pixel where the engine lit vertices, and only the Stock look draws them (the Refit look draws none) (#1954). (accepted: Per-pixel vs per-vertex lighting and Stock look only)
- [ ] Wave lights: the first enhancer colour is fixed by the first enhanced craft STA64 sees in a run (visible to the player), where the original fixes it at the first one it draws; a mod flag for a per-weapon colour could follow if a mod asks for one (#1954).
- [ ] Wave lights: the engine's clock for the wave (`t`) is taken as STA64's game clock (it stops while the game is paused); whether the original's runs on while paused is not traced (#1954).
- [x] Armada I nebula light: a nebula whose `one_in_n_chance_of_light_source` is 0 or below, with the switch on, makes the original divide by zero; STA64 gives it its light (#1785). (accepted: Original divides by zero so STA64 choice is harmless)
- [ ] Special ordnance lights: the fields (stasis and the like) and reflector shells the tracked special weapons leave carry no light; whether the original's field objects are ordnance that carry `lightColor` is not traced (#1989).
- [ ] Ghost lighting keys (`ghostAmbient`, `ghostDiffuse`, `ghostSpecular`, #2054): how the engine lights its out-of-sight copies with them is not traced yet; measure before drawing them.
- [x] Wave lights: a wave-lit unit's slot takes the wave clock every frame, so the whole shared fade buffer is uploaded every frame while any wave light is drawn; sending the clock once (a uniform) would keep the buffer still (review nit, #2066). (accepted: Performance nit)
