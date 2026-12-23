# Fleet Operations torpedo models (PR #2236)

## Needs your check

- [?] Fleet Operations torpedo models (#2214): compare a `unitorpedo` shot drawn as its `shotGeometry` model with the original in FO 3.x, FO 4 and Roots: orientation along the flight, size, the model's glow and trail nodes, and whether its `team*` groups take a team colour (STA64 draws none; not measured for this class).

## Follow-ups

- [x] Fleet Operations torpedo models (#2214): a `unitorpedo` shot whose `Sprite` is in the table but not additive keeps the class-coloured bolt; the hooks draw that sprite whatever its blend. Done: drawn with its own blend (`render/fx/stock_shots.rs` `blend_key`).
- [x] Fleet Operations torpedo models (#2214): the sim does not fly `unitorpedo` as the engine's guided missile (it is not one of the torpedo classes of `ordnance_flight`); the drawn model follows the straight line or the sim's row like the other torpedoes. Done: the sim flies it by the stock torpedo flight under the Fleet Operations profiles (branch `odf/fo-shield-contact`), so the drawn model follows the sim's row.
- [ ] Fleet Operations torpedo models (#2214): the Remaster look still draws the class as one class-coloured bolt, with `lightColor` not tinting it (`weapons.rs` name colour wins).
- [ ] Fleet Operations torpedo models (#2214): measure the cost of spawning a model scene per shot under heavy torpedo fire (many escorts firing hook-class pulses; bench later) and pool the scenes if it shows.
- [ ] Fleet Operations torpedo models (#2214): read whether the hooks draw a `unitorpedo` model's `team*` groups in the owner's team colour (static first, then the bench line above); STA64 draws none (interim, `render/fx/stock_shots.rs` `pose_models`). Roots data draws such models, so `shotGeometry` stays partial for Roots until this is settled.
