# Main menu: each Fleet Operations game's own form, title only without a main picture (#2238, part of #2224, #2225)

## Needs your check

- [?] Main menu (#2224, #2225): Fleet Operations 3.x or 4.0 install, or a mod for them, under the Stock look: the buttons sit in one column of small pills on the picture's panel, Map Editor above Options, the version line under them, and no title over the picture. Bench: one frame of the 3.x and the 4.0 main menu to check the column and the label size against it (only read from the hook so far).

## Follow-ups

- [ ] Main menu button size (#2224): the originals size each main menu button to the mounted button art; STA64 keeps the stock pill size and stretches a mod's art into it (a mod with a slightly narrower pill shows it a few pixels wider).
- [ ] Main menu label size (#2224): the 3.x/4.0 column's label height is arranged (the share of the button that Roots' frame shows) and looks larger than the original's; size it from the font the main form gives its buttons (the form's button style call in its create handler sets a smaller size for 3.x/4.0 than for Roots; whether that value is points or pixels was not read).
- [ ] Main menu version (#2224, #2225): the 3.x/4.0 form's version line stays empty when the install declares no version; where the original's version label takes its text from was not read.
- [ ] Start-up log (#2225): log the mounted mod, its profile and its version once at start-up, for diagnostics (the main menu's version line and Options > Mod manager show the version today).
- [ ] Main menu form inside a Roots install (#2213): a mod with a 3.x or 4.0 asset version gets the 3.x/4.0 form because it runs under that profile; whether the Roots hook would show its own form over such a mod's smaller picture belongs to the profile decision of #2213.
