# PR #TBD: open selection lists show every entry

| what | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| open selection list (setup sides, teams, control, lobby, options, map editor) | all | at most eight rows, the rest only by wheel or keyboard and with no sign of them | every row while the list fits the window; only a taller list scrolls, with a scroll bar | the original's list grows with its entries (read from the executable, static) |
| where the list opens | all | below the field, above it when only that fits, else below and cut off by the window | below, else above, else moved up over the field so that it ends inside the window | follows from showing every row |
| highlighted row under a resting pointer | all | took the highlight when the list scrolled under the pointer | takes it when the pointer moves | STA64's own: keyboard scrolling and a list that opens under the pointer keep their row |
| Escape on an options page with an open list | all | left the page | closes the list | STA64's own |
