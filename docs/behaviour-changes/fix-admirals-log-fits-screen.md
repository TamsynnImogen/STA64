# PR #3009: An Admiral's Log made for a larger screen fits the game window

Evidence grade: not measured (STA64's own rule; what the engines draw of a layout that reaches beyond their shell canvas is not established). That the layouts of the reference installs lie on their game's canvas: read from data.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Canvas of the classic Admiral's Log window (`tabRect1`, `betweenTabSpace`, `playerButtonRect1`, `interPlayerHeight`, `saveButtonRect`, `doneButtonRect`, `dialogWinRect`) | Sta2Classic, Fo3, FleetOps4, Fo4 (Roots) | always the shell canvas of the game whose rules the mod runs under; a layout made for a larger canvas was drawn too large and cut off at that canvas, with the save and done buttons outside the game window | a layout whose tabs, player buttons, save and done buttons and screen rectangle all lie on that canvas: unchanged. Otherwise the canvas grows just enough to hold them, to at most 1600x1200, and the log is scaled into the game window. A rectangle that reaches beyond that limit is left out and stays cut off, as before; so does one with a negative position | a player could not close the log by its buttons (playtest of a mod whose layout is made for the Roots canvas, in a build that ran it under Fleet Operations 4 rules) |
