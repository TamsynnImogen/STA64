# PR #2513: special-weapon hotkeys follow each game

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet Operations 3.x, Fleet Operations 4 and Roots builds run the same path unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| input map `wc_` controls | Sta2Classic, Fo3, FleetOps4, Fo4 | ignored: a key bound to one did nothing | a press is a click on that weapon's special button for the selected craft that carry it, with the object under the cursor as target object (left out of the givers when two or more are selected; an aimed weapon fires at it at once or the press is refused by its target keys) | the palette reads these controls and runs the button's command from the key |
| aimed special by key over empty space | Sta2Classic, Fo3, FleetOps4, Fo4 | no key | starts the weapon's target pick | the palette enters the weapon's targeting mode |
| STA64's formation keys and order height key on a key a `wc_` control uses | Sta2Classic, Fo3, FleetOps4, Fo4 | the key set a formation or lifted the order point | the key gives only the special-weapon control while its chord is pressed or held; other keys keep STA64's action | the originals give such a key only the control |
