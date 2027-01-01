# PR #3004: Accented letters in the larger font sizes and in mod descriptions

Evidence grade: read from data (the font files and their textures, the menu's caption section), except where a row says STA64's own. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `@referenceWidth`, `@referenceHeight`, `@reference` in a font file with several `page` lines | all | The first declaration of the file was used for every page. A later page whose texture has another size was cut at the wrong place: in the larger font sizes, letters above ASCII (umlauts, accented letters) showed as another sign or as a gap. | Each page is cut with the size declared last above its own line. | The font files declare a size per page, as sprite tables do for any sprite. |
| A glyph with a width whose cell in the texture is empty | all | Drawn from the font: a gap in the word. | Drawn in STA64's own font at the same size, like any letter the font lacks. The space, the no-break space and the soft hyphen stay the font's. | The fonts keep an empty cell for letters they were not drawn with. STA64's own. |
| `info.ini` of a mod not saved as UTF-8 | all | Every byte above ASCII in the name, description, author and version became a replacement sign. | Read as Windows-1252, as the other text files of an install. | The games' text files are Windows-1252. |
| In-game menu: the entry that gives up a mission, the entry that ends the program, the entry that opens the log | all with such captions in `label.map` | STA64's English words, beside entries in the install's language. | The install's caption for the same entry, from the section of the original's in-game menu. STA64's own entries, and the entry that leaves a match that is no mission, keep STA64's words. | The install has words for these entries. |
