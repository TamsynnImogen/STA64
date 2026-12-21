# PR #2407: Button colours reach the dialogs and the Roots recharge fill

Evidence grade: read from the executable, static (button defaults and value scan); read from the Roots hook, static (recharge fill; Evolution inferred).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `colorNormal`, `colorMouseOver`, `colorPressed`, `colorActive`, `colorDisabled` left out of the shared button ODF | Sta2Classic, Fo3, FleetOps4, Fo4 | the present colours as a plain tint on the grid, STA64's own tints on every other standard button (INTERIM) | the engine's own grey for each missing state, in display values, on every standard button; no file at all gives all five greys | the engine reads the keys over defaults it sets before the file |
| a face colour with fewer than three numbers, an unreadable part or a part outside 0..1 | Sta2Classic, Fo3, FleetOps4, Fo4 | the key counts as left out | up to three numbers read in turn, a missing or unreadable part is zero, a part outside 0..1 is used as written (STA64 clamps the product per channel) | the engine scans three floats into a zeroed colour and clamps nothing |
| researched special-weapon button while recharging, one ship or station selected | FleetOps4, Fo4 | locked, face drawn whole in the disabled colour | enabled; face at half its state colour with a sweep at the full colour over the recharged share | the hooks draw this fill on enabled buttons |
