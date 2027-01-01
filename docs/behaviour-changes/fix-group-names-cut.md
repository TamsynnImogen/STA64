# PR #3002: Ship names on group icons look as in Roots

Evidence grade: read from the Roots hook and the engine, static, except where a row says STA64's own. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Font of the ship names on group icons | Fo4 | A larger font of the install: the small one was not read. | The small font (`FontSmall_<size>.spr`). | The hook names that font. |
| Place of the name in `infoMultiShipName_#` | Fo4 | Top left. | Each line centred, the last line on the rectangle's bottom edge; a second line goes up. | The hook's label is set so. |
| Start of a centred line of HUD text in the stock fonts | all | Possibly between two pixels. | On a whole pixel. | The engine starts a text on a whole pixel; between two, smooth sampling blurs it. |
| Name longer than its rectangle | Fo4 | Cut at the rectangle: with a height of one line only the top edge of the letters showed. | Not cut. A name with a character the small font lacks is drawn in another font, as before, and still cut. | The engine does not cut text. |
| Comment lines inside the glyph tables of a `page` font file | all but Sta1Classic, which read them already | The page was dropped; a font without another page was not read. | Passed over. | The engines draw from such a file. |
| Fewer widths than glyph positions in a `page` font file | all | The page was dropped; a font without another page was not read. | The last width stands for the missing ones. | The engines draw from such a file. Which width they take is not read: STA64's own. |
