# Open selection lists show every entry (PR #2624)

## Needs your check

- [?] Instant Action with a mod of eight or more sides: open the Side list and, on an eight-seat map, the Team list of the player's row. Every entry shows, in a small 4:3 window and on an ultrawide one.

## Follow-ups

- [ ] The setup lists Random first; the original lists it last (read from the executable, static).
- [ ] A barred side disables Launch and shows the reason with the map's name. Establish how the original words and shows its refusal (Launch stays pressable there or not), and whether a change between two maps of the same barring game type keeps the choice; STA64 resets it on every map change.
- [ ] In-game Options: Escape with a list open still leaves the page (the front end's options pages close the list first). Fix it once the pending change to the menu's Escape handling is merged.
- [ ] Long names run past the right edge of an open list (seen at 1920x1080 with two-word side names); the list keeps the field's width. In a small window (800x600) it is worse: the closed fields shrink with the screen, the list and its text do not. What the originals do with a name too long for the list is not measured.
- [ ] The text colour of an open list's rows in the originals is not measured; STA64 picks dark or light ink by the row picture's brightness.
