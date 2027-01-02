# Sprites and particles blend as they are named

## Follow-ups

- [ ] Particles with an alpha blend are drawn in the order they were made, one batch per picture, not back to front (`render/particles.rs`). What the originals do was not read.
- [ ] A block-compressed KTX2 picture (BC7) keeps its alpha under `additive`, `translucent` and the solid names (`render/textures.rs` `set_alpha`): its blocks cannot be rewritten in place. Decode it, or let the shaders drop the alpha, if a mod needs it.
