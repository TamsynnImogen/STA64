# Admiral's Log layout from the log ODF (PR #1821)

## Follow-ups

- [ ] Admiral's Log: labels are drawn 16 canvas pixels high (`LINE`) with the theme's font role. The engine draws every label through the shell's font chooser at the shell's button text size, table cells centred, list entries left, both word-wrapped and not cut at their rectangle, and copies the buttons opaque (read from the executable, static). Missing in STA64: which of the install's fonts the shell's chooser gives for a height, so the size cannot be set yet; labels are still cut at their rectangle. Check the FO `.png` art (alpha is honoured) and the separator between label and figure.
- [ ] Admiral's Log in FO profiles (bench only): window placement and scale on a large desktop.
- [x] Admiral's Log: the save button keeps STA64's own text export and status line (the engine writes its own file name and shows a one-button popup). (accepted: Save button keeps own text export; deliberate deviation)
- [x] Admiral's Log: the Fleet Operations hooks replace the window background with a picture of their own and paint the localised log title onto it (read from the hook, static; the title text source partly inferred); STA64 draws the layout's background in every profile. (accepted: STA64 draws the layout background in every profile; deliberate deviation)
- [x] [FO3 FO4 Roots] Admiral's Log: the original's log keeps each ship's own name, and a replacement with `replacementKeepName` renames its entry (read from the hooks, static); STA64's log lists classes only. Give the entries the ships' names. (done: the Ships screen heads each entry with the ship's name and its class)
