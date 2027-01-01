# Interface art is smoothed in the Fleet Operations family

## Follow-ups

- [ ] The originals draw interface art half a pixel off (no correction for the pixel centre: read from the executable, static), so their smoothing is not the same on the left and the right edge of a picture; STA64 centres it (`render/gui_sprites.rs` `page_tinted`, `texture.filter.point-interface`).
- [ ] A button that recharges and a partly filled weapon picture are composed from their own cell alone, so nothing of the neighbouring cell shows at their edges while they fill (`render/gui_sprites.rs` `recharge_art`, `render/picture_fill.rs`).
