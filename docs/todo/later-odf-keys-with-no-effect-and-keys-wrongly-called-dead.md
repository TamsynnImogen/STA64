# Later: ODF keys with no effect, and keys wrongly called dead (fix/no-effect-odf-keys, 2026-12-10)

Ignored on purpose, interim parts (read from the executable, static):
- [ ] Utritium ball `damageValue`: no effect in any game; the ball fires its own non-special weapons every update. STA64 still uses the key as a damage aura in Armada II and Fleet Operations because the ball's weapons do not fire there yet (Armada I already fires them). Fire them in the Armada II family, then drop the aura and the key.
- [ ] Utritium field growth in Armada II and Fleet Operations: `scaleCount` is ignored and its constructor default stands in; what drives the field's size there (`scaleValue`'s consumer) is not traced.
- [ ] Resource extraction beam: no game reads `extractionInterval`; the original's pulse interval is not traced, so STA64 drains every tick. The pulse also emits an impact spark and hull-hit sound each tick (about 30 a second); the sim owner (#883) throttles the presentation once the interval is traced.
- [x] The generated ODF tables show `x` only for keys known to exist in the game. The handbook game filter uses those presence markers, and `ignored` still carries the support rules.
- [x] Armada I `timeAtMaxSize`: the original matches it as a line prefix, so `timeAtMaxSize=3` (no space before `=`) is ignored there; STA64 reads both forms (the parser keeps no spacing). (accepted: STA64 parser is more lenient; harmless)
- [ ] Chant `SpeedModifier`: in Armada II and Fleet Operations only hover-controlled craft take it; STA64 applies it to every craft (no craft control modes yet).
- [ ] `ship` and `miner` relay flags in Armada I: the original reads neither, STA64 still uses `ship` for mobile producers and `miner` for who mines in every profile; profile-gate them.
- [ ] `logoFileNames` in Armada I and Armada II: neither engine reads it; STA64 draws it through the extension's `logoDecal` keys in every profile. Decide whether a mod's `logoDecal` keys count as asking for it there.
- [x] Fleet Operations `eventStandDown` and `eventCancelBuild`: read, never played in Armada I or II; the FO hooks' voice table is not settled. (no effect in FO3 FO4 Roots; ignored there: The FO hooks read `eventStandDown` and `eventCancelBuild` into their unit voice table but, like Armada I and II, nothing ever asks for those two lines; mark the FO profiles ignored. The hooks' build start, finish and cancel announcements are a separate computer voice chosen by `constructionVoice`; read from the executable, static)
- [ ] Shield-hit tint in Fleet Operations 3.x (`rules.rs` damage tint): the 3.x hook always draws hits white; STA64 tints them (RTS_CFG rule, not an ODF key).
Has effect, not implemented (the modding guide or the old key list called them dead):
- [ ] Ion storm `Rotation`, `ScalingStepSize`, `ScalingCount` (spin and growth) and background planet `Rotation` (spin), Armada II and Fleet Operations.
- [ ] Repulsion wave `waveLength`, `segments` and `rays` (wave shape), Armada II and Fleet Operations.
- [ ] Shockwave ring `fadeFactor` and `shockwaveMinimum` (smallest exploding object that makes a ring): parsed, not drawn.
- [ ] `pitchOmegaFractionAtRest`, `pitchAlphaFractionAtRest` (pitch at rest) and `combatPhysicsFile` (physics set in combat), Armada II and Fleet Operations.
- [ ] `avoidanceClass` (obstacle avoidance; Roots also lets one class fire while cloaked), `upBuffer` and `downBuffer` (placement clearance; Roots ignores `upBuffer` and raises the `downBuffer` default).
- [ ] `SELF_DESTRUCT` and `SPECIES_MINE` command relay flags (generic requirement flags; command files name `SPECIES_MINE` in Armada II and Roots).
- [ ] Fleet Operations `explosionSprite` and `explosionDuration` (beam impact effect of every ordnance).
- [ ] Armada I `buttonBorder` (weapon button border style).
- [ ] Roots keys on renamed engine slots: `hitChanceMod` (weapon hit roll), `shieldScale` (shield hit size, in place of `upBuffer`), `lifeTimer` on the latinum nebula (expiry, in place of its `rotationSpeed`). Roots `detectCloak` on probes is copied into the probe's scanner: bench-check whether it reveals cloaked craft.
