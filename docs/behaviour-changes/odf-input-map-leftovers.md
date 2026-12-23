# PR #2524: Input map: aimed specials from hotkeys, held engine controls, double-click channels

Profiles: the Armada II family (stock Armada II, Fleet Operations 3.x, Fleet Operations 4, Roots); Armada I and
Native read no input map.

| key / rule | profiles | before (STA64) | after | why / grade |
|---|---|---|---|---|
| `wc_` hotkey of an aimed special with no palette button, over empty space or the first selected craft | A2, FO3, FO4, Roots | nothing | the weapon's own target pick starts; a click fires it from the selected craft that carry it | the original enters the weapon's targeting mode whatever the palette shows (executable, static) |
| `commandHotkeys` pair whose label is one of the engine's held controls | A2, FO3, FO4, Roots | command given once, on the press | command given on the press; a map pick is armed again on every frame the chord holds (an order or toggle is not repeated, STA64's divergence) | those controls are level controls in the engine's control table, so the original repeats the command each frame (executable, static); STA64 does not send one sim command per frame |
| input map chord line naming a mouse double-click channel | A2, FO3, FO4, Roots | never down | down from the second press of that button within 0.4 s until its release | the channels are discrete mouse channels (executable, static); the window and lifetime are STA64's own (INTERIM) |
