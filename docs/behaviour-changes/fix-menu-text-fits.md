# PR #2995: Long list rows and the log's player buttons stay inside their boxes

Evidence grade: the list rows: not measured, STA64's own rule, the one its list of saved games has. The player button:
that the text breaks at words, is cut at the button's edges and has the icon drawn over it is read from the
executable, static (Armada II; the other games of the family inferred); that STA64 breaks and cuts it at the icon is
its own rule, not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A row of a menu list (maps, the map editor's maps, missions) whose text is wider than the list | all | the text ran out of the list over the picture behind it | cut at the edge of the row | STA64's own: nothing may stand beside the list |
| Second line of a player button in the Admiral's Log | Sta2Classic, Fo3, FleetOps4, Fo4 | one line, which ran under the race icon; the winner's word was partly hidden | broken at words and cut at the button's lower edge, as the original does; broken before the icon, where the original breaks at the button's right edge | the original's face is narrow enough to end before the icon; the fonts STA64 draws with are not |
| Name on such a button | the same | ran under the icon | cut before the icon, never broken | STA64's own: a broken name would push the winner's word out of the button |
