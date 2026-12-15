# Movement and map-object keys from sweep slice R4 (PR #1966)

## Needs your check

- [?] Fleet Operations (3.x, 4.0, Roots): order a ship at rest a short move to empty space and compare how fast it gets going with the original; STA64 now accelerates at `backwardAccel` times the forward acceleration for the whole approach to a point at rest (read from the hook, static; bench question in #1772).
- [?] Any profile: an ion storm with `Rotation` set stands still; background planets and black holes still turn.

## Follow-ups

- [x] Pitch: `pitchOmegaFractionAtRest` and `pitchAlphaFractionAtRest` scale the pitch rate and acceleration above impulse speed only, with the same at-rest factor as the turn keys (Armada II engine, read from the executable, static). STA64's smooth model has no pitch (heights move as in the native model), so the keys stay unread until a pitch servo exists; then `pitchDefault` and `pitchDefaultSpeed` with it. Done in the sweep M2 flight PR (`docs/todo/odf-m2-flight-mines.md`).
- [ ] Stock Armada II requested speed: the stock servo asks for the signed chase velocity along the nose; STA64 floors it at zero, so a chase point abeam or behind inside the turning circle on an intermediate leg gets the zero-request approach instead of the original's chase loop with a negative target speed (continues the `docs/todo/later.md` line on the speed-zero brake).
- [ ] `shieldPad`: the shield hit ellipsoid and the minimap footprint already take the pad as measured; whether the engine's bounding radius grown by the pad is also the object's collision radius (`UnitDef::radius`, SIM-32) is not settled, and changing that radius moves every collision. Trace the consumer, then change the radius in one PR with its digests.
- [ ] Nebula `damageValue`: a negative value now deals damage on draws above zero (the drawn amount stays floored at zero); what the engine's damage call does with a negative amount (heal or nothing) is not traced.
- [x] Nebula `damageValue` below zero with `damageVariance = 0`: `combat::casualty::varied` returns the value unfloored when the variance is not positive, so the nebula tick deals a negative amount and raises shields (or hull) instead of the stated floor at zero. Floor the drawn amount in `nebula.rs` and add a test (review of #1966; needs a build).
- [ ] Ion storm `damageValue`: a negative value is still read as zero (the engine keeps it as a negative whole number); its effect is not traced.
- [ ] Ion storm `damageValue` in Armada I: not re-traced; STA64 keeps the fraction there.
- [x] `backwardAccel` absent under the Fleet Operations hooks: the original leaves the value undefined; STA64 takes the forward acceleration. (accepted: backwardAccel undefined in original; forward fallback)
- [ ] Deferred from sweep slice R4 (tracked in #1967): the stock Armada II dogfight switch to the combat physics set for smooth craft; the planet-shield system (`hitPoints`, `hitPercent`); the refuge nebula type for the AI; the Roots rules of `lodShift` and `percentNebulaWarn`; Armada I's `collisionRadius` override of the object radius; the asteroid force model (`orbitingSpeed`).
