# PR #1862: Admiral's Log Ships, Build, Battles and Tally screens drawn from the log layout

Evidence grade: read from the executable, static (rows marked N are STA64's own interim rules, not measured). Native and the Remaster look keep the themed dialog; Armada I has no log.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| individual screens | Sta2Classic, Fo3, FleetOps4, Fo4 (classic looks) | STA64's own entry list inside the frame, clipped, no scrolling | laid out from the screen's own layout keys, clipped to the list window, with a scroll bar (not Tally) | the engine draws them from the layout |
| overlays | same | not drawn | `verticalOverlay` and `horizontalOverlay` at their `_0` and `_1` rectangles, tinted with the selected player's colour | the engine's individual screens draw them |
| `SCROLL_TAB_DOWN` | all | not read | still not read (documented as ignored) | no engine reads it |
| Ships list | same | active ships and stations counted per class | one entry per ship or station (name, picture by base ODF name, how it came, how it ended), six filter buttons by `shipClass` (absent: smallest craft, starbase: station, unknown: that default; last button takes the rest) | the engine's Ships screen |
| `creationLabel`, `recycledLabel` | same | not read | the race ODF's keys name the commissioned and recycled lines; absent: the engine's default keys, up to 32 characters | the engine reads them |
| Build list | same | event list incl. colonies | per class: first-built time, built, lost, with four sort buttons (N: sort directions, the date's meaning) | the engine's Build screen |
| Battles list | same | one line per loss | per battle: losses of the seat, its allies and its enemies (N: losses within 20 s make one battle) | the engine's Battles screen has these columns |
| Tally | same | active, built and lost per class | per class built, lost, kills, destroyed, plus effectiveness texts in their rectangle (N: formula and wording) | the engine's Tally screen |
