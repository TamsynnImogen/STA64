# PR #1714: FX and explosion keys follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I,
stock Armada II, the engine every Fleet Operations build runs and the FO 3.x
hook).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `length` absent | all | the fireball lived as long as its sprites' flipbooks | the fireball lives the engine's default length and cuts sprites still playing | the engines start the countdown at the prototype's default |
| `rate`, `radiusFactor`, `fadeFactor` absent (ring) | all | no shockwave ring was drawn | the ring grows, fades and ends with the engine's defaults | the shockwave class defaults every key |
| `rays`, `texture`, `dbName` absent | all | no ring mesh, no ring, no fireball model | the engine's default ray count, ring texture and explosion model | as above |
| `color` absent (ring) | all | the ring's tint stayed zero, so the ring was not seen | the engine's default tint | as above |
| self-destruct or ground-ordnance shockwave without `rate` or `radiusFactor` | all | no blast: the unit's self-destruct or the ground ordnance dealt no shockwave damage | the blast grows at the default rate to the default radius factor and deals its `damageBase` | the shockwave class defaults both keys |
| shield-hit damage tint | Fo3 | tinted by shield strength | always white, whatever `SHIELD_EFFECT_DAMAGE_COLORED` says | the FO 3.x hook removes the engine's tint branch |
| `logoFileNames` | Sta1Classic, Sta2Classic | its texture was drawn through `logoDecal#` | ignored; the registry text of `logoDecal#Text` stays | neither engine has the key |
