# PR #1821: Admiral's Log window drawn from the log layout ODF in the classic looks

Evidence grade: read from the executable, static (stock Armada II; the Fleet Operations 3.x and 4.0
engines and Roots run the same log code, Roots with a larger canvas and four changed drawing
constants), unless the row says otherwise. Armada I and the Native profile have no log; the native UI
profile (`lcars`) keeps STA64's themed dialog.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| log window | Sta2Classic, Fo3, FleetOps4, Fo4 (classic looks) | STA64's themed dialog: a title, a row of tab buttons, seat buttons, eight entries per page with Previous and Next | the window background, screen frames, tab, player, save and done button art from the install, placed by the layout ODF's keys on the game's shell canvas, fitted to the window without stretching | the engine draws the log from that file and that art |
| tabs | as above | themed buttons, the current one disabled | tab art per tab, the current tab's own art; tab n at the first tab's x plus n times width and `betweenTabSpace`; the label from the game's string table, centred at a fixed offset from the top | the engine's tab strip |
| player buttons | as above | a row of seat buttons above the entries, hidden on the Score screen | one button per seat, stepping down by height plus `interPlayerHeight`, on every screen; name (at most 15 characters), team line and winner label; the race icon masked by the player colour; the highlighted art only for the selected player on the Battles, Ships, Build and Tally screens | the engine's player buttons |
| Score, Military, Economy screens | as above | one text row per seat (Score) or per figure (Military, Economy) of the selected seat | a table of every seat: columns at the header rectangles, header labels from the game's label file, cells in the player's colour, rows below the headers stepping by the row height and `betweenPlayerSpace`; a null header rectangle hides its column | the engine's table screens |
| Timeline, Battles, Ships, Build, Tally screens | as above | STA64's entry list, eight per page | the screen's frame art with STA64's entry list inside the screen rectangle, clipped (interim, until those screens follow their own layout keys) | the frames are the engine's; the contents are not done yet |
