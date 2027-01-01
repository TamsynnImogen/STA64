# An Admiral's Log made for a larger screen fits the game window (fix/admirals-log-fits-screen, PR #3009)

## Needs your check

- [?] [FO Roots] End a match in a mod that brings its own Admiral's Log layout and pictures, in a 16:9, a 21:9 and a 4:3 window: the whole log with its Save and Done buttons is on screen.

## Follow-ups

- [ ] [A2 FO3 FO4 Roots] What the engines draw of a log layout that reaches beyond their shell canvas is not measured; STA64 enlarges the canvas and scales the log down (`window_canvas` in `admirals_log/stock.rs`). A rectangle with a negative position or beyond `LARGEST_CANVAS` is still cut off, and so is the part of a large background picture beyond the last rectangle.
- [ ] [FO4] A layout made for the larger Roots canvas that runs under Fleet Operations 4 rules fits now, but keeps that game's race icon place, text insets and font size in its buttons, so they sit a little off in the larger art.
