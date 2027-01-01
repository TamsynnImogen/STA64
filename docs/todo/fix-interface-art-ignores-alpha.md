# Interface pictures whose material ignores the alpha are drawn solid

## Follow-ups

- [ ] The objectives panel, the bridge scene and its layers, cursors and the marks over ships read their pictures through `page` or `Face::of` (`render/gui_sprites.rs`) and still blend a `default` picture by its alpha. The panel and the bridge should follow the same rule; for cursors and marks settle first how the originals draw them.
- [ ] [A1] What `opaque` shows on interface art: the game has no such material; STA64 blends by the alpha (not measured).
- [ ] Whether the texels an `@skip` colour clears stay clear under `default` in the interface was not determined; STA64 keeps them clear (`settle_alpha`, `render/gui_sprites.rs`).
