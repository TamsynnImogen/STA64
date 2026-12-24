# PR #2558: Roots bench results: race colours, Doppler, gate sounds, hover bracket

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shared team colour (race colour keys) | Armada II family | an object past the culling distance still set the colour that shared models take | it sets none until the camera is near enough to draw it | measured in Roots; the same engine routine in the family (executable, static) |
| `dopplerFactor`, `distanceFactor` | FO 3.x, FO 4, Roots | pitch kept within one octave | linear in the closing speed, no octave bound; a source receding faster than sound stands still | measured in Roots; the others run the same sound system (static) |
| camera velocity for the shift | FO 3.x, FO 4, Roots | per second of real time | per second of game time, none while paused | measured in Roots; the others static |
| listener height | FO 4, Roots | at the camera | lowered, except in a cineractive | hook, static |
| sounds of a unit (weapon, cloak, mining, gate) | Armada II family | stayed where and as loud as they started | move with the unit at its velocity; level and pan follow the camera | executable and hooks, static; measured in Roots |
| looping ambient sounds | Armada II family | never shifted | shifted by the camera's motion only | measured in Roots; the others static |
| sounds of an object (weapon, cloak, mining, gate) and sight | Armada II family | decided once, when the sound started | silent while the player does not see the object, a ship that has fully cloaked included. FO 3.x, FO 4 and Roots play it on muted, so it is back when the object is seen again, and start it unseen too; stock Armada II ends it for good | gate sounds measured in Roots; the rest executable and hooks, static |
| sounds of an object that is gone | Armada II family | played on where they were | end with it | executable and hooks, static |
| fade with distance | FO 4, Roots | inverse distance with `rolloffFactor`, cut off at the maximum distance from the camera | a square between the minimum and maximum distance, silent at the maximum, measured from the lowered listener; `rolloffFactor` has no effect; ambient loops too | hook and sound system, static; levels measured in Roots |
| sounds beyond the maximum distance | FO 3.x | not started | keep the level they have there | hook, static; its sound system's documented model (inferred) |
| looping ambient sounds and sight | Armada II family | every object in reach | only objects the player sees | executable and hook, static |
| selecting a unit | Roots | a marker under it, bars only on hover or damage | its shield and hull bars, no marker | measured |
| hovering a unit | Roots | the Armada I marker flat under it, special energy bar included | the install's bracket facing the camera, no special energy bar | measured |
| `shieldScale`, selection | Roots | no effect in the default look | sizes the bracket | measured |
