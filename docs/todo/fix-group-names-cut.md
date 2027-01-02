# Ship names on group icons look as in Roots

## Needs your check

- [?] Roots: the ship names on the icons of a selected group against the original at one window size: font, place and the line above for a long name. They are read from the hook and the executable only.
- [?] Fleet Operations family: which width the engines take for a glyph a font file gives a corner but no width (`SpriteFont::parse` in `render/sprite_font.rs` repeats the last one, STA64's own).

## Follow-ups

- [ ] Roots: a ship name with a character the small font lacks is drawn in another font and cut at its rectangle, so with a rectangle one line high hardly anything of a wrapped name shows (`clip_to_rect` in `ui/hud/stock/info.rs`); it goes with the line in `fix-broken-umlauts.md` that keeps the stock font and placement for the other letters of such a label.
