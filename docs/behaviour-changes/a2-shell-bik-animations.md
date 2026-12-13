# PR #1927: Stock Armada II Main Menu and Single Player hover Bink animations

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Main Menu & Single Player hover `.bik` animations (`UiProfile::Armada2`) | Sta2Classic | Quadrant buttons and Single Player campaign cards showed only static frames on hover | Plays the mounted looping `.bik` clip over the hovered/focused Main Menu quadrant or Single Player campaign card, plus the matching faction emblem `.bik` in the Single Player centre panel, via `MovieTarget::Panel` and stops playback on unhover or exiting the front end (executable, static) | Restores stock Armada II's animated hover feedback on Main Menu and Single Player |
