# Asset records brought up to date, Armada I's title font, the free freighter's race (PR #3033)

## Needs your check

- [?] [A1] A mission that types a title at its start shows it in the game's title font instead of the text font. Read from the executable only: compare the letters, their size and their place with the original.
- [?] [A2 Roots] A mining station built by a construction ship of another race than its class's (a captured or assimilated one): its free freighter has the station's race and look. In Armada I it keeps the race of its class.

## Follow-ups

### Glows (Part of #2949)

- [x] [A1 A2 FO3 FO4 Roots] Glows, nebula puffs and shots that lie over each other add up as stored colour numbers in the originals, and were added as light in STA64. (done in `fix/stored-glows`, for what the Stock look draws with its own materials; the rest is in `fix-stored-glows.md`)

### Records: gaps that had no line

- [ ] [A1 A2] Menu backgrounds: the originals ask for a full-screen background by its bare file name in the engine's search for game files first and open the path only when that finds nothing (read from the executables, static); STA64 opens the path only (`ui/shell_art.rs` `read`). Not read: which folders and archives that search covers for a picture. Read that first; if a picture there can win, ask the mounted layers by name before the path. No installed game was seen to have such a picture (`texture.shell.bmp`).
- [x] [FO3 FO4 Roots] Continues the menu picture line of `fix-assets-textures.md`, which asked what STA64 does: under a standalone mod STA64 does not mount the game below, so a menu picture the mod lacks gives STA64's own panel, where the hooks still find the game's (read from the hooks, static). A fix needs a lookup for menu pictures only that asks the game below after the mounted layers; the content digest, file lists and textures must not see that layer. No installed standalone mod lacks a picture its menus use (`texture.shell.bmp`, `sta_vfs`). (accepted for Roots too, docs/DIFFERENCES.md)
- [ ] [FO3 FO4 Roots] Continues the settings copy line of `fix-assets-textures.md`: two static readings disagree on whether the copy also comes before the mod's folder for ODF and other game files. Settle it with one bench run (an own mod with one ODF value and one picture in both places) before turning the order: it changes the content digest for players who have such a copy, and ADR 0004 D2 and D6, the handbook page on installing mods and `odf-content-loading-sweep.md` name today's order. Fleet Operations 3 and 4 keep the copy under the user's application data, which lies inside the game's own prefix outside Windows (`texture.search.mod-layers`).
- [ ] [A1] Fonts: tooltips and chat lines keep STA64's own size; the original draws every text but the mission title in its one text font at the screen's scale. Not read: whether any caller scales a font, and the size the title is drawn at (`render/stock_font.rs`, `font.size-sets`).
- [x] [A2] Continues the font line of `fix-assets-sprites.md`: a second static reading agrees that the letter advance is not rounded, against the older measurement STA64 follows. One frame of Armada II at a width between the font sizes decides; the placements fitted to frames at the fonts' own widths must not move (`render/sprite_font.rs`, `font.strips`). (measured: not rounded; fix in the Armada II family) (done in fix/asset-bench-rules)
- [x] [A1 A2 FO3 FO4 Roots] The transparency of a texture table entry (model files before 1.7) becomes the alpha of the part's vertices in the original (read from the Armada II executable, static; Armada I's drawing not followed). STA64 drops it (`a2fmt/src/sod.rs`). It shows only on an entry blended by alpha, which would fade, and on a solid one with an alpha picture, which would be cut a little higher; no installed file has either. To follow it: carry the value to the part's material for those two cases (`sod.table.transparency`). (accepted: docs/DIFFERENCES.md)
- [x] [A2 FO3 FO4 Roots] The flag word of a listed texture: the height-map bit is used, the other bits are not looked at, and what the original does with one was not read; no installed file sets one (`sod.mesh.texture_flags`). One static reading, then follow what a mod's file could show. (accepted: docs/DIFFERENCES.md; the word is a load flag, read in `fix/asset-round-2b`)
- [x] [FO3 FO4 Roots] Continues the `@cursor` line of `fix-assets-sprites.md`: STA64 does not scale the cursor with the window in the Fleet Operations family (`ui/cursor.rs` `scales_with_window`, interim), but the hooks were found not to change the cursor's drawing (static), so the original should scale it as Armada II does. One frame decides. (settled: the hooks take out the engine's step that sets the cursor's scale from the window; read from the hooks of 3, 4 and Roots, static, and measured in Roots at two window sizes)

### Second readings asked for

- [ ] Still waiting for a second reader: `texture.size.limits` (its line is in `fix-textures-at-a-distance.md`), and Armada I's own drawing of a table entry's transparency (`sod.table.transparency`; the Armada II reading is confirmed).
