# PR #2624: open selection lists show every entry

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| open selection list (setup sides, teams, control, lobby, options, map editor) | all | at most eight rows, the rest only by wheel or keyboard and with no sign of them | every row while the list fits the window; only a taller list scrolls, with a scroll bar | the original's list grows with its entries (read from the executable, static) |
| text on the rows of an open list with row art | all | always the dark ink, unreadable on the nearly black rows of Fleet Operations and Roots | light on dark row art, dark on light row art, decided by the picture's brightness, so a mod's rows are covered too | STA64's own rule; the original's text colour is not measured |
| where the list opens | all | below the field, above it when only that fits, else below and cut off by the window | below, else above, else moved up over the field so that it ends inside the window | follows from showing every row |
| highlighted row under a resting pointer | all | took the highlight when the list scrolled under the pointer | takes it when the pointer moves | STA64's own: keyboard scrolling and a list that opens under the pointer keep their row |
| Escape on a front end options page with an open list | all | left the page | closes the list | STA64's own |
| sides barred by `canPlayCollectLatinum`, `canPlayCaptureTheFlag`, `canPlayColonizePlanets` (setup and network lobby) | Sta2Classic, Fo3, FleetOps4, Fo4 | missing from the side lists on maps of that game type | listed and selectable; while one is chosen there is no launch and the screen names the side (a joiner on one cannot get ready; saving such a setup is refused too); a map change still drops a barred choice (setup: Random, lobby: the first allowed side); Random never draws one | the original lists them, resets the choice when the game type changes and refuses the launch (read from the executable, static) |
