# Leftovers of the review of the asset work (crew parts, additive sprites, hull light)

## Needs your check

- [?] [A2 FO3 FO4 Roots] A starbase that loses crew shows its fire and vented plasma only when the crew is nearly gone; other stations show it as before. Read from the executables, not measured on a starbase.
- [?] [Roots] Maps with a dense star sky: the star sheets that have an alpha channel are bright now. No original frame of such a map to compare with.

## Follow-ups

- [ ] An additive mesh group of a model drawn unlit (skies, the field model of a stasis weapon, `render/model_scene.rs`) is still dimmed by its picture's alpha; hull parts and sprites add the whole colour. Check whether an installed model has such a picture before changing the skies.
- [ ] [FO3 FO4 Roots] Whether the extension changes how the crew share reaches the `crew` parts was not followed; the rule is read from the engine's own routine.
- [ ] [A1] With STA64's own HUD on an Armada I install, a button whose sprite has the `default` material and a picture with an alpha of zero stays invisible (`render/gui_sprites.rs`: only the Armada I HUD ignores the alpha there).
- [ ] The rule that such buttons ignore their picture's alpha is not applied by `cpu_page` and `recharge_art` (`render/gui_sprites.rs`). Only a mod that sets the Armada I HUD on Fleet Operations content reaches them.
- [ ] A PNG or KTX2 page of such a button keeps its alpha (the fallback in `page_tinted`, `render/gui_sprites.rs`).
- [ ] Inside one indirect batch Bevy leaves the order of the instances to the GPU, so two alpha-blended sprites of one look at the same place may be drawn in either order. Seen only as a rounding difference between additive sprites. Check whether it shows on overlapping nebula sprites, and whether drawing the transparent phase directly costs anything.
- [ ] ADR 0009 calls its gate "byte-equal"; the test now holds that for direct drawing and allows two levels for indirect drawing (`render/sprites/gpu_tests.rs`). Say so in the ADR, whose open one-level difference may have the same cause.
- [ ] The GPU test `static_offset_model_and_symbol_are_exclusive_on_gpu` (`render/strategic_gpu.rs`) fails on `main` too: the model is still shown in the first frame after the camera moves far away. Only runs with `STA64_GPU_TESTS=1`, so CI never showed it. Find out whether the test or the handoff is wrong.
