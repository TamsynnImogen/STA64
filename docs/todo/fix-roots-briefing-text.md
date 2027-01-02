# Fonts in a finer picture (`fix/roots-briefing-text`)

- [?] Armada I: whether a font in a picture larger than its `@reference` is drawn larger there too. STA64 draws it by its numbers; the font of the typed mission title is such a one (`FontRule::draws_picture_texels` in `render/stock_font.rs`).
- [ ] Objectives window, Roots: the caption of the OK button is black in the original and white in STA64. Find out which rule colours it and whether the other buttons with a caption follow it.
- [ ] Fleet Operations looks: a setting for larger interface text on large screens. The original's text does not grow with the window past its largest font, so at 1440 lines and more it looks small. Proposed: off by default, one factor on the glyph scale (`glyph_scale` in `render/stock_font.rs`), which the linear sampling keeps smooth; the objectives window then also needs an inset for the boxes at its left edge.
- [?] Interface art of the Armada II family in a picture whose sides are no powers of two: whether the engine takes it as the corner of a larger picture, as it does a font (`picture_space` in `render/sprite_font.rs`). Look at one such picture of an install next to the original.
