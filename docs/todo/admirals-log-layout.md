# Admiral's Log layout from the log ODF (PR #1821)

## Needs your check

- [?] Admiral's Log, classic looks: compare the log window with the original (background, tab strip, player buttons with race icons, save and done buttons, the Score, Military and Economy tables) in stock Armada II, Fleet Operations 3.x and 4.0 and Roots; bench checklist #1772.

## Follow-ups

- [ ] Admiral's Log: the Timeline, Battles, Ships, Build and Tally screens still show STA64's entry list inside their frames, clipped and without scrolling (LOG-B #1748, LOG-C #1749).
- [ ] Admiral's Log: table cell text separators, the label fonts and sizes, the line alignment inside multi-line cells (the labels are centred, as the engine's label flags suggest: inferred), and whether tabs, buttons and art use the shell colour key are not established (static follow-up or bench).
- [ ] Admiral's Log: a player button's team line shows the team number; the engine's own team status text is not traced.
- [ ] Admiral's Log: the Fleet Operations hooks' art search folders beyond the `.png`-first rule, and the Fleet Operations 4.0 and Roots window-enhancement hook (placement, scale), are not established.
- [x] Admiral's Log: the save button keeps STA64's own text export and status line (the engine writes its own file name and shows a one-button popup). (accepted: Save button keeps own text export; deliberate deviation)
- [x] Admiral's Log: the Fleet Operations hooks replace the window background with a picture of their own and paint the localised log title onto it (read from the hook, static; the title text source partly inferred); STA64 draws the layout's background in every profile. (accepted: STA64 draws the layout background in every profile; deliberate deviation)
