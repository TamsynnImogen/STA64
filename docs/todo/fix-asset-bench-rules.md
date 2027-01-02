# Measured picture rules: interface animation, letter advance, level files, world sprites (PR #3042)

- [x] [A2 FO3 FO4 Roots] While an object fades near the camera the original blends all its materials by their alpha, `default` and `alphathreshold` sprites too, and draws no bump maps (measured in Armada II; Roots showed no fade at the same distance). STA64 does not follow (`render/model_scene.rs`). (done in fix/assets-leftovers; what stays different is accepted, docs/DIFFERENCES.md)
- [x] [A1] `default` on a sprite node of a model is solid by a static reading; STA64 cuts it at half alpha. No installed sprite node under it has an alpha channel (`textures::rules::node_default_is_solid`). (done in fix/assets-leftovers)
- [?] [A1] The letter advance: the code reads as a float pen; STA64 rounds each advance up, as before. One frame at a window width other than 640 decides (`stock_font::FontRule::pen`).
- [x] [FO3 FO4] The transporter glow without its picture: Fleet Operations 3 and 4 were not run; STA64 draws nothing there (`textures::rules::plain_transport_glow`). (Fleet Operations 3 and 4 draw it plain now: nothing in their hooks touches that drawing, static; fix/assets-roots-rest)
- [ ] [A1 A2 FO3 FO4 Roots] Colour and visibility animations of interface pictures are not played, and neither is any animation on the objectives panel, the bridge frame or the marks over units other than the rank (`render/gui_sprites.rs` `Motion`).
- [?] [A2 Roots] A far ship whose texture has only one or two level files stays as sharp and restless as the last of them: compare with the original in motion.
- [x] [FO4 Roots] A keyed DDS on a sprite node under `default` keeps the cut, so its unkeyed texels under half alpha disappear too; the original ignores the alpha there. No installed picture shows it (`render/textures.rs` `node_blend`). (done in fix/assets-leftovers)
- [?] [A1] Whether a texture without level files is drawn from its one size was not read for Armada I.
