# PR #2558: Roots bench results: race colours, Doppler, gate sounds, hover bracket

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shared team colour (race colour keys) | Armada II family | an object past the culling distance still set the colour that shared models take | it sets none until the camera is near enough to draw it | measured in Roots; the same engine routine in the family (executable, static) |
| `dopplerFactor`, `distanceFactor` | FO 3.x, FO 4, Roots | pitch kept within one octave | linear in the closing speed, no octave bound; a source receding faster than sound stands still | measured in Roots; the others run the same sound system (static) |
| camera velocity for the shift | FO 3.x, FO 4, Roots | per second of real time | per second of game time, none while paused | measured in Roots; the others static |
| listener height | FO 4, Roots | at the camera | lowered, except in a cineractive | hook, static |
| sounds of a unit (weapon, cloak, mining, gate) | Armada II family | stayed where and as loud as they started | move with the unit at its velocity; level and pan follow the camera | executable and hooks, static; measured in Roots |
| looping ambient sounds | Armada II family | never shifted | shifted by the camera's motion only | measured in Roots; the others static |
| `openSound` | Armada II family | decided once, when the gate opened | silent while the player does not see the gate, heard again with it; FO 3.x, FO 4 and Roots also start it unseen | measured in Roots; the others static |
| selecting a unit | Roots | a marker under it, bars only on hover or damage | its shield and hull bars, no marker | measured |
| hovering a unit | Roots | the Armada I marker flat under it, special energy bar included | the install's bracket facing the camera, no special energy bar | measured |
| `shieldScale`, selection | Roots | no effect in the default look | sizes the bracket | measured |
