# Interface pictures (#3035): Armada I cuts them out; one list for the panel, the bridge and the marks; race cursors by game

## Needs your check

- [x] [A1] The selected unit's picture in the info panel was smoothed and now shows its texels with a hard rim, as the material's point filter has it (read from the executable, static; seen in a frame of the original at the same resolution).
- [?] [A1] The HUD's rims under Armada I content: buttons, bars and icons whose pictures have half-clear texels now end in a hard rim, with nothing of the map showing through them. Compare with the original at the same window size.

## Follow-ups

- [ ] `@anim` on buttons and panel pictures is still not played (the rank marks play it). The originals run a sprite's animations in every interface draw, looping (read from the executables, static), and the animation's own length divided by its frames gives the step; a frame series of Roots showed a clearly slower step, which is not explained. What it needs: one bench series of an animated button (time per step, whether two buttons step together, the first frame), then the cursor's frame code (`ui/cursor.rs` `frames_of`, `frame_at`) shared with `GuiButton` and `GuiImage` on one clock (`option.anim`).
- [x] `@snap_to_pixel`: the Armada II family moves the left and top edge of such a sprite to the whole pixel below plus a quarter when it draws it in the interface and does not round its size (read from the executable, static); Armada I does not know the word. STA64 lays every HUD node out on whole pixels, edges and size alike, so the word changes nothing and a bar's far end can differ by part of a pixel. What it needs: a layout step that floors only the origin of pictures whose sprite has the word and keeps their fractional size, and for the bars over ships a snap of the projected corner (`render/overlays/readout.rs`) (`option.snap-to-pixel`).
- [ ] Cursors and the marks over units keep their alpha in Armada I content: how the original draws them under `interface` and `default` was not read (`ui/cursor.rs` `resolve`, `render/overlays/`; continues the line in `fix-interface-art-ignores-alpha.md`).
- [ ] Rank marks are looked up for every number of a fixed range and skip gaps; the original counts up and stops at the first missing number (read from the executable, static; `render/overlays/rank.rs` `load_art`).
- [ ] The bridge scene is not rebuilt when only the race's table changes while it is on screen; it reads the new table the next time it is built (`ui/bridge_scene.rs` `drive`).
- [ ] The cut is made on the picture's texels, so a cut picture that is drawn larger than its texels shows their steps, as the original's point filter does; a PNG or DDS replacement at a higher resolution is cut at its own resolution. A KTX2 page is not cut (continues the line in `fix-asset-review-leftovers.md`).
- [ ] Whether a cursor's race variant is tried follows the profile of the mounted content; the originals follow the program that runs it: with the hook library every mount tries it, without it none does (read from the hook libraries and the executables, static). No installed case differs (`ui/cursor.rs` `looks_for_race_variant`).
- [ ] [FO3, FO4, Roots] The HUD panels that the hook library loads by name try `<name>_<race>` first; STA64 does so for cursors only (continues the line in `fix-assets-sprites.md`; `table.race-suffix`).
