# Main menu: picture layout and title follow the mod's own art (#2238, part of #2224, #2225)

## Needs your check

- [?] Main menu (#2224, #2225): Fleet Operations 3.x or 4.0 install, or a mod for them, under the Stock look: the buttons sit in one column of small pills on the picture's panel, Map Editor above Options, the version line under them, and no title over the picture. Bench: one frame of the 3.x and the 4.0 main menu to check the column (only read from the hook so far).

## Follow-ups

- [ ] Main menu button size (#2224): the originals size each main menu button to the mounted button art; STA64 keeps the stock pill size and stretches a mod's art into it (a mod with a slightly narrower pill shows it a few pixels wider).
- [ ] Main menu label size (#2224): the 3.x/4.0 column's label height is arranged (the share of the button that Roots' frame shows), not read from the hook's button font.
- [ ] Main menu form inside a Roots install (#2213): a mod with a 3.x or 4.0 asset version gets the 3.x/4.0 form because it runs under that profile; whether the Roots hook would show its own form over such a mod's smaller picture belongs to the profile decision of #2213.
