# The last small rules for models, textures and sprites (PR #3054)

- [?] [FO3 FO4 Roots] The mouse cursor in a window larger than the interface was drawn for: it should stay one texel to a pixel, where Armada II's grows (read from the hooks, static; `ui/cursor.rs` `look`). One frame decides.
- [?] [Roots] A building's placement ghost with the assimilated look: the executable asks for one race for all ghosts, taken to be that of the player who places it (`units/assimilated.rs` `picture_has_look`). Place one building as the assimilating race and as another.
- [?] [Roots] Small interface icons from `.dds` pages in a small window: they should be as soft as in the original (`gui_sprites.rs` `sprite_face_image`).
- [?] [A1 A2 Roots] A ship with a wormhole generator: its model moves while the wormholes are open and comes to rest when they close (read from the executables, static).
- [ ] [A1] The size and the sampling of the mouse cursor were not read; it is cut out at half alpha (read from the executable, static), STA64 blends it (`ui/cursor.rs` `look`, `sprite.option.cursor`).
- [ ] [FO3 FO4 Roots] Pictures of the HUD in an `alpha` material, planet signs and fonts from a `.dds` page are drawn from the largest level; the original uses the levels there too where the material does. Not read which do (`texture.mip.dds-chain`).
