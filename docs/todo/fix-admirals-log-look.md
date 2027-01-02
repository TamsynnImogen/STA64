# How the Admiral's Log looks (fix/admirals-log-look)

## Needs your check

- [?] [A2 FO3 FO4 Roots] Lose a ship to an enemy ship and open Ships: the entry ends with the line that names the enemy ship (its own name, or its class), and under it, set in, its class and side in brackets.
- [?] [A2 FO3 FO4 Roots] Build screen: it opens by date, earliest first. Press the date button again: latest first. Press another column: same direction.
- [?] [A2 FO3 FO4 Roots] Ships, Battles or Build with a long list: take the slider and pull it. The list follows in whole lines and stops following while the pointer is off the bar.
- [?] [A2 FO3 FO4 Roots] Player buttons: a campaign mission and a match of single sides show ally, neutral or enemy under each name; a match with teams shows the team number.
- [?] [A2 FO3 FO4 Roots] Tally: one row per ship class, under the class names of the game's own texts; column headers and the Ships filter buttons in the game's own words.
- [?] [FO3 FO4 Roots] A mod with its own `.bmp` of a log picture, over a game that has the `.png`: the mod's picture is drawn.

## Follow-ups

- [ ] [A2 FO3 FO4 Roots] Ships screen: the engine also writes a line for every fleet a ship joined and for every ship it defeated, and sets the date at the start of each line (read from the executable, static); STA64 writes neither line and ends its lines with the time.
- [ ] [A2 FO3 FO4 Roots] Ships screen: a ship lost to a nebula has a wording of its own in the engine (read from the executable, static); STA64 does not know that cause and says the cause is unknown. Kills made before a save of an older build have no killer either.
- [ ] [A2 FO3 FO4 Roots] Tally: which class rows the engine lists for a side that never had a ship of a class, and by which compare it orders the rows, is not read; STA64 lists the classes a side had and orders them by the shown name.
- [ ] [A2 FO3 FO4 Roots] Player buttons: STA64 takes a match to have teams when two sides share one; the engine asks the setup's own alliance option, which STA64 does not keep. The engine leaves the line empty for a side without a start position.
- [ ] [A2 FO3 FO4 Roots] Ships filter: the first button's text is STA64's own word. The executables hold a text key for it; whether the engine uses it is not read.
- [ ] [A2 FO3 FO4 Roots] Scroll bars: the engine counts the list in lines, so its last step ends on a whole line; STA64's list ends where its content ends. Whether a dragged part of a line is dropped or rounded is not read.
