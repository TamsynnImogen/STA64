# Interface art is smoothed in the Fleet Operations family

## Follow-ups

- [ ] The originals draw interface art half a pixel off (no correction for the pixel centre: read from the executable, static), so their smoothing is not the same on the left and the right edge of a picture; STA64 centres it (`render/gui_sprites.rs` `page_tinted`, `texture.filter.point-interface`).
- [ ] A button that recharges and a partly filled weapon picture are composed from their own cell alone, so nothing of the neighbouring cell shows at their edges while they fill (`render/gui_sprites.rs` `recharge_art`, `render/picture_fill.rs`).
- [ ] A sprite on a model that faces the camera keeps its size in the originals, whatever size the nodes above it or the whole unit have (read from the executables, static); STA64 scales it with them: a small craft enlarged in the strategic view, the wormhole gate. Compare one scaled unit on the bench before changing it (`render/sprites.rs`, `render/units.rs` `place`; `node.billboard`, `anim.scale`).
