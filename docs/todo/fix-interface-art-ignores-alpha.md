# Interface pictures whose material ignores the alpha are drawn solid

## Follow-ups

- [ ] Cursors and the marks over ships read their pictures through `page` or `Face::of` (`render/gui_sprites.rs`) and still blend a `default` picture by its alpha; settle first how the originals draw them. (The objectives panel and the bridge scene follow the rule now.)
- [ ] [A1] What `opaque` shows on interface art: the game has no such material; STA64 blends by the alpha (not measured).
- [ ] Whether the texels an `@skip` colour clears stay clear under `default` in the interface was not determined; STA64 keeps them clear (`settle_alpha`, `render/gui_sprites.rs`).
