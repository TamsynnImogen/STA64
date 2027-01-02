# The last small rules for models, textures and sprites (PR #3054)

- [x] [FO3 FO4 Roots] The mouse cursor in a window larger than the interface was drawn for: it should stay one texel to a pixel, where Armada II's grows (`ui/cursor.rs` `look`). (confirmed by a second reader: the hooks of 3, 4 and Roots take out the engine's scaling, static; measured in Roots at two window sizes)
- [ ] [FO3 FO4 Roots] A cursor with a soft alpha: started as usual these games cut it out at half alpha (read from the executable and the hooks, static), STA64 blends it (`ui/cursor.rs` `Look::Texels`, `sprite.option.cursor`). No installed cursor has a soft alpha; a mod's would look softer.
- [x] [Roots] A building's placement ghost with the assimilated look: the executable asks for one race for all ghosts, that of the player who places it (`units/assimilated.rs` `picture_has_look`). (confirmed by a second reader: the race is the one the interface is set up for, the local player's; read from the executable, static)
- [?] [Roots] Small interface icons from `.dds` pages in a small window: they should be as soft as in the original (`gui_sprites.rs` `sprite_face_image`).
- [?] [A1 A2 Roots] A ship with a wormhole generator: its model moves while the wormholes are open and comes to rest when they close (read from the executables, static).
- [ ] [A1] The size and the sampling of the mouse cursor were not read; it is cut out at half alpha (read from the executable, static), STA64 blends it (`ui/cursor.rs` `look`, `sprite.option.cursor`).
- [ ] [FO3 FO4 Roots] Pictures of the HUD in an `alpha` material, planet signs and fonts from a `.dds` page are drawn from the largest level; the original uses the levels there too where the material does. Not read which do (`texture.mip.dds-chain`).
