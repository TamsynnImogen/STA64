# PR #1802: Effects per game: default death explosion, unibeam drawn as a phaser, FO impact explosion choice and size

Evidence grades: the default death explosion and the classes that read it, read from the executable, static (Armada I,
stock Armada II, Roots' engine; the Dominion War and Evolution engines derived); the craft-derived classes read from
data. `unibeam`, `explosionHit`, `explosionShieldHit` and `explosionSizeFactor`, read from the hooks, static (3.x,
Evolution and Roots hooks alike). Not measured on the bench yet (#1772).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `fireball` absent | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | a craft whose definitions never set it (a few stock craft in every game, not only mod craft) had no death explosion and no death sound | it dies with the engine's default explosion (and its sound) when the install or mod has that file; planets take it in the Armada II family only; Native unchanged | the engines read the key in the craft class, whose root prototype names a default |
| `unibeam` look | Fo3, FleetOps4, Fo4 | no muzzle flare; under the Stock look not drawn as a stock beam | drawn as a phaser under the Stock look, with its `flareSprite` muzzle flare (`flareRadiusMultiplier` too) | the hooks build `unibeam` on the engine's phaser class and give it no drawing of its own |
| impact explosion choice (`explosionHit` / `explosionShieldHit`) | Fo3, FleetOps4, Fo4 | the shield one when the hit did shield damage | the shield one while the target's shields on the hit facing are above zero after the hit, else the hull one (the hit that empties them shows the hull one) | the hooks test the target's shields after the stock hit |
| impact explosion size | Fo3, FleetOps4, Fo4 | `Radius` | `Radius` times `explosionSizeFactor` (default 1) | the hooks multiply the two |
| impact explosion classes | Fo3, FleetOps4, Fo4 | any ordnance class with the keys raised them (pulses, artillery, other torpedoes) | beams, photon torpedoes and Uni torpedoes only (Uni torpedo: not traced, INTERIM); the hit sound falls back to the stock hit sound for the others | the hooks raise them from the beam hit path and the photon torpedo's hit only |
