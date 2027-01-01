# Accented letters in the larger font sizes (PR #3004)

## Needs your check

- [?] German, French or Spanish install, a campaign mission, window wide enough for the larger fonts: headings, race names and menu buttons show their accented letters (no other sign, no gap), and the in-game menu's entries for giving up the mission, ending the program and the log are in the install's language.

## Follow-ups

- [ ] Map files: the description of a map (its title in the map lists when it is literal text and no string key) and the names of map objects the HUD shows (planets and the like) are read as UTF-8, so a Windows-1252 letter becomes a replacement sign; the legacy scene files and the text form of a map likewise. Reading them as Windows-1252 needs the writer to store them back in the same bytes (`sta_bzn`, its round-trip tests pin the current reading).
- [ ] An Armada I map with a letter above ASCII in its title or a label is refused as a whole (`sta_bzn::a1`): read such text as Windows-1252 instead.
- [ ] Mission Lua files are handed to Lua as raw bytes: a hand-written script saved as Windows-1252 with an accented letter in a caption or objective raises an error or shows a replacement sign. Decode the script text before loading it, or say in the handbook that scripts are UTF-8.
- [ ] Registry text on hulls (`render/decals/text.rs`) still draws the font's `?` for a letter the font lacks or has an empty cell for; it has no scalable fallback.
- [ ] The in-game menu's questions ("Abort the mission?", "Quit the game?") keep STA64's two lines although the install has a message for both in its popup sections; the save screen already takes them. The entry that leaves a match that is no mission keeps STA64's words: what the originals show there is not read.
- [ ] Wrapping measures a letter with an empty cell at its own narrow cell width (not as the font's `?`, as for a letter outside the table), while the system's sans-serif draws it wider: a wrapped line with many such letters can run a little over its box.
- [ ] A label with a letter whose cell is empty leaves the stock text rule as a whole (`sprite_font.rs` `resolve_text`, `stock_tooltip.rs` `measure_wrapped`): font choice and placement change for the whole label, not only for that letter. Keep the stock font and placement for the other letters and set only the lacking run in the sans-serif.
- [ ] A letter above ASCII the game's font lacks is drawn in a sans-serif font found at fixed paths of the player's system (`sprite_font.rs` `load_scalable_fonts`); where none is there it is still an empty box. Draw the baked font (ADR 0007 T4) in place of the system font.
- [ ] A sign that is no letter (dash, ellipsis, quotation mark) with an empty cell in the stock fonts is still a gap: it cannot be told from a spacer a mod leaves empty on purpose.
