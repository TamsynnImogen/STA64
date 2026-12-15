# Rumble explosions, cloak look and small render rules (#1989, #1728, #1973, #1739, #1740, #1790)

## Needs your check

- [?] Rumble explosion (#1989): Bench (#1772) a Fleet Operations rumble impact with a strength above one: the camera's step size and direction against the original, whether the scroll follows the map's axes or the view's, and whether a rumble out of the player's sight shakes.
- [?] Cloak ripple (#1739): Bench (#1772) an engage and a disengage in stock Armada II and in Roots under the Stock look: the ripple's shape and speed against STA64's, and a Fleet Operations `cloakingdeviceimp` ship fully cloaked.
- [?] Ripple and rumble on screen (#1739, #1989): look at a cloak engage and a rumble impact in a played match on an install. The headless `--frames` scenes take no timed cloak or fire order, so no frame was taken for this PR; the unit tests pin the arithmetic and the buffer lanes.
- [?] Cloaked material (#1739): Bench (#1772) what a fully cloaked stock-device ship looks like in stock Armada II: the engine names a texture no install ships, so what it draws in its place is not known.

## Follow-ups

- [ ] `createObject` (#1989): the hook builds this object at a rumble explosion on its first frame. It is a game object with weapons, so it is sim work (lane A), not drawn here.
- [x] Rumble: a `rumbleArea` of zero or below shakes nothing (the hook divides by it; its result not traced). Only the overview camera shakes, not a scripted shot or the tactical view. (accepted: Edge case and scripted shots excluded)
- [x] Cloak ripple: worked out per pixel; the engines work it out per vertex and blend it across each face. Armada I has no vertex ripple, but its transition material's phase moves per device call; not drawn. (accepted: Per-pixel ripple is deliberate and A1 phase not drawn)
- [x] Cloaked material: the stock device's fully cloaked look (the engine's cloaked texture material, Armada I and II) is not drawn; the craft keeps its own textures at the cloaked opacity. (dup of odf-render-rumble-cloak.md:8 cloaked material question)
- [ ] Enhanced-cloak light (#1739): the white wave light on craft inside an allied cloak enhancer needs the view to say which craft an enhancer covers (sim view); the hull wave lights of `render/stock/wave_lights.rs` can draw it.
- [ ] Armada I starfield (#1740): the counts, like the sizes, come from the middle detail row; the original reads the row of the current detail level (needs a detail setting).
- [x] Cloak ripple, review of #2078: the ripple test (`the_ripple_shows_through_the_transitions_of_a_stock_device`) skips four frames either side of each opacity change for the interpolation lag; one or two would do, and a `cloakingdeviceimp` craft's ripple while fully cloaked has only a unit test of `shimmer_motion`, no app-level one. (accepted: Test tuning nit)
- [x] Cloak ripple, review of #2078: each part's box is taken from its mesh as STA64 bakes it (node transforms applied), the engines' from the mesh in its own frame; a part turned against the model's axes gets its wave along other axes. (accepted: Wave axes differ only for turned parts)
- [x] Fade buffer, review of #2078: `the_shader_reads_slots_of_the_same_size` pins `SLOT_VEC4S` but not the shader's `MAX_WAVES`; and every faded or wave-lit unit now draws one material copy per part rather than per shared material (more copies and draw batches while a unit fades or carries a wave light). (accepted: Test pin and draw batch cost nit)
