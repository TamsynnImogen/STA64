# Admiral's Log layout from the log ODF (PR #1821)

## Needs your check

- [?] Admiral's Log, classic looks: compare the log window with the original (background, tab strip, player buttons with race icons, save and done buttons, the Score, Military and Economy tables) in stock Armada II, Fleet Operations 3.x and 4.0 and Roots; bench checklist #1772.

## Follow-ups

- [ ] Admiral's Log: labels are drawn 16 canvas pixels high (`LINE`) with the theme's font role; the engine uses the shell's button text size and font chooser. Check the FO `.png` art (alpha is honoured, the engine copies buttons opaque) and the separator between label and figure.
- [ ] Admiral's Log: make a player button's second line follow the match type: in single-player matches and in matches without teams show the seat's relation to the local player (ally, neutral, enemy, or no relation for an observer); in multiplayer and Instant Action team matches show the team label and number, and nothing for a seat without a start location. (fix: A player button's second line depends on the match: in a single-player match, and in any match without teams, it names the seat's relation to the local player (ally, neutral, enemy, or no relation when the local player is not a seat); in a multiplayer or Instant Action team match it shows the team label and the seat's team number, and stays empty when the seat has no start location; read from the executable, static)
- [ ] Admiral's Log art in FO profiles: the hook tries `.png` then the original name folder by folder; STA64 (`candidates` + `find_map`) looks for the `.png` in every mount before any original, so a mod's `.bmp` loses to the base game's `.png`. Same loader for ship pictures. Bench only: window placement and scale on a large desktop.
- [x] Admiral's Log: the save button keeps STA64's own text export and status line (the engine writes its own file name and shows a one-button popup). (accepted: Save button keeps own text export; deliberate deviation)
- [x] Admiral's Log: the Fleet Operations hooks replace the window background with a picture of their own and paint the localised log title onto it (read from the hook, static; the title text source partly inferred); STA64 draws the layout's background in every profile. (accepted: STA64 draws the layout background in every profile; deliberate deviation)
- [x] [FO3 FO4 Roots] Admiral's Log: the original's log keeps each ship's own name, and a replacement with `replacementKeepName` renames its entry (read from the hooks, static); STA64's log lists classes only. Give the entries the ships' names. (done: the Ships screen heads each entry with the ship's name and its class)
