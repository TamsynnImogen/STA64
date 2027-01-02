# Sprite tables are read as the originals read them

## Needs your check

- [?] A colour key that cannot be read (a blank line among the keys of a `colour` animation, which some installed fade-outs have as their last key) repeats the colour of the key before it in STA64; what the originals take was not determined. Compare one such explosion late in its fade on the bench (`a2fmt::spr`, `anim.colour`).

## Follow-ups

- [ ] A race that names no interface table gets none; the originals then read a default table (`render/gui_sprites.rs`, `table.gui`).
- [x] Fleet Operations and Roots try `<name>_<race>` first for every picture that the HUD's panels load by name (not for buttons, backgrounds and the pictures of the selection display); STA64 does so for cursors and the selection bracket's model only (read from the hook library, static). Needs a switch per picture (`render/gui_sprites.rs` `art_tinted`, `ui/cursor.rs` `candidates`; `table.race-suffix`). (accepted, docs/DIFFERENCES.md)
- [x] Interface pictures do not play `@anim`; the originals run a sprite's animations on every draw in the interface too: a button picture with `@anim` steps through its rows and wraps (measured in Armada II; the pace was not pinned down) (read from the executables, static; `render/gui_sprites.rs`, `option.anim`). (measured: length over keys in game time) (done in fix/asset-bench-rules)
- [x] `@snap_to_pixel`: the original puts such a sprite on a whole pixel in the interface; STA64 does not read the option (`option.snap-to-pixel`).
- [x] `@tile_u`: the original repeats the whole picture along a beam, STA64 the sprite's rectangle; look at the installed beams whose rectangle is not the whole picture (`render/fx/stock_shots.rs`, `option.tile-u`).
- [x] `@cursor`: compare how cursors are drawn (the original cuts them out at half alpha and does not tint them) and refuse a line whose sprite is far wider than its reference, as the original does (`ui/cursor.rs`, `option.cursor`). (done in fix/assets-roots-rest; the refused line is accepted, docs/DIFFERENCES.md; Armada I: `fix-assets-roots-rest.md`)
- [x] A table without a reference size: interface art (`render/gui_sprites.rs` `crop`), cursors (`ui/cursor.rs`) and fonts (`render/sprite_font.rs`) take the size of the picture; the originals take 256 by 256. Many of our own test tables rely on it. (accepted: a row in `docs/DIFFERENCES.md`, Drawing) (done in `fix/asset-records`)
- [x] A sprite line under no `@tmaterial` is drawn additive, STA64's own rule; the originals give it `default` (`sta_assets::spr_anim::sprite_blend`). (done in fix/assets-leftovers)
- [ ] A `width` animation changes the cut-out of any sprite in the original; STA64 reads it for fonts only (`sta_assets::spr_anim::sprite_uv`, `anim.width`).
- [x] Armada I draws interface art as a cut-out, not blended (`render/gui_sprites.rs`, `blend.interface-a1`).
- [x] Fonts from sprite tables, against the original (read from the executable, static; `render/sprite_font.rs`, `font.strips`): a page line's own corner is added to the offsets; the strips are told apart by their field, not their name, and the pages by their letter; a caret underlines the next character in every text; the underline is one pixel; a line break at the end adds no line; a font whose picture is larger than its reference is drawn larger; a long word is never broken; the widths of a strip are whole numbers in the original, STA64 keeps a fraction where a font file has one; text without the per-line mark is placed as one block. (what no installed font or text reaches is accepted, docs/DIFFERENCES.md)
- [ ] The credits table is not read: there is no credits screen (`table.credits`).
- [ ] `@skip` colours are read as numbers from 0 to 255; the originals read 0 to 1 and take white for anything above (read from the executables, static). Compare with the installed tables before changing it.
- [ ] An `@animation` whose interpolation word or `@auto` word is unknown: the originals stop reading the block and keep an animation without keys; what that plays was not read. STA64 keeps it as one that never animates (`a2fmt::spr`, `anim.interp`).
- [ ] A key time written with a leading `+` adds to the time before it in STA64; where exactly the originals look for the sign was read two ways (`a2fmt::spr`, `anim.colour`). No installed table writes one.
