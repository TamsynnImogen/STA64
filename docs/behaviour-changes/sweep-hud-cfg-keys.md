# PR #2103: Help button tooltip modes and the tooltip frame; HUD cfg key re-audit

Evidence grade: read from the executable, static (Armada II; Fleet Operations and Roots run the same executable, their hook not checked).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| help button of the button panel (`helpButtonArea`) | Sta2Classic, Fo3, Fo4, FleetOps4 (Armada II and Fleet Operations looks) | drawn disabled; a click did nothing | steps the tooltip mode: at the pointer, framed, off, and round again; starts at the pointer at each launch (interim: the original starts from the player's profile) | the original's help button cycles these three modes |
| tooltips in the framed mode | Sta2Classic (Armada II look with its stock fonts) | (no such mode) | the short text stays at the pointer; after the verbose delay the verbose text shows in the frame laid out by `frameLocation` and the `tooltipFrame*Rect*` keys | the original's framed mode |
| tooltips in the framed mode, other looks | Fo3, Fo4, FleetOps4, or a sheet without the frame keys | (no such mode) | as the pointer mode (verbose text at the pointer); interim | the frame is drawn only where the stock tooltip box applies |
| tooltips in the off mode | Armada II and Fleet Operations looks | (no such mode) | no tooltip of interface elements or units | the original's off mode |
| help button's verbose tooltip (STA64's own fallback text) | Armada II and Fleet Operations looks | said the button turns tooltip help on or off | says it switches tooltips between the pointer, a fixed frame and off | describes what the button now does |
