# ODF key verdicts per game: shields, races, effects, voices (D7)

Gaps the per-game verdicts (static, from the re-audit) show between STA64 and the originals. Docs only; no code changed.

## Follow-ups

- [x] `weaponRed`, `weaponYellow`: the original slows reloads at yellow and red crew in all five games; STA64 has the rule but `crew_weapon_delay` is off in every profile. The original skips craft whose class has no crew cost, STA64 skips craft without a crew maximum (#883).
- [ ] `shieldGeneratorHitpoints`: a destroyed generator only stops regeneration in the original and the remaining shields keep absorbing; STA64 zeroes the shields each tick while the generator is off (#883).
- [ ] `shieldGeneratorRepairTime`: the Armada II family repairs a destroyed generator in place and re-enables it at full health; STA64 repairs systems only at yards and with repair beams (#883).
- [ ] `shieldDelay`: Armada I arms the hold when the pool empties; Sta1Classic has no `shield_zero_hold` (#883).
- [ ] `shieldDelay`: a nebula without the key keeps the interim total wait; the original uses a short fixed off-timer plus the craft's delay.
- [x] `shieldsReturned`: absent has a non-zero engine default, zero in STA64; the Armada II engineering-team rule itself was not traced. (matches: Armada II engineering team: when its ordnance reaches a live craft, all of the craft's systems are repaired at once and its shields are raised to `shieldsReturned` times their maximum if they are lower (never lowered); the absent value is a fixed built-in default, not zero. STA64 does the same (the key file already carries the default; the "zero in STA64" in this line is out of date); read from the executable, static)
- [ ] `lengthScale`, `radiusScale`: Armada I's per-class root defaults were not read. (settled: `lengthScale` and `radiusScale` are inherited from the parent class; at the root each beam class has its own built-in defaults (different per class and per key, mostly not one), so a beam ODF that leaves them out is not drawn at unit scale. STA64 should use each class's root defaults instead of one; Armada I's root defaults were not read in this pass; read from the executable, static)
- [ ] `minimalUnits#`: parsed only; the minimal and super start-unit modes and the third resource level need a setup option and loadout (#1790).
- [ ] `cityTextureName`: an absent key uses the engine's default stem in the Armada II family; STA64 draws no layer (#1790).
- [ ] `normalCrew`, `lotsCrew`, `normal*` and `lots*`: absent is zero in the engine; STA64 keeps crew as unset and falls back to the config header when a race sets no stock (#1790).
- [ ] `ghostAmbient`, `ghostDiffuse`, `ghostSpecular`: absent is zero in the engine, none in STA64.
- [x] `lightFalloffStart`, `lightFalloffRange`: read but no light is drawn; Fleet Operations hooks give every object class a light (#1783). Done in #2003 (shot and object lights) and odf/render-lights (tracked special ordnance).
- [ ] `initialDistance`: the transwarp drive does not read it (the owner only stops during charge-up) and the fusion gather reach is a different rule (#1783).
- [ ] `finalDistance`: the original scales formation slots by final over initial distance and closes at a fixed speed; STA64 uses a contact distance (#1783).
- [ ] `effectRadius`: no clamp in the engines; STA64 clamps a nebula radius and defaults a hazard radius (#1783).
- [ ] `eventRadius`: black holes run only in the Armada profiles; the Fleet Operations engines run the same routine.
- [ ] `eventAcknowledge`: special-weapon orders use it as an interim; the Armada II family picks silence, attack or acknowledge by the weapon's speech keys.
- [ ] `avoidMe`: Armada I also drops the object from the path obstacle filter; not modelled.
- [ ] `reflectionRatio`: the Roots-only rule (no effect or sound at zero) is applied in every profile (dormant).
- [x] `cityTextureName`: marked ignored for Armada I, but STA64 reads the key in every profile (dormant: no Armada I race sets it). (accepted: cityTextureName read in A1; no A1 race sets it)
- [?] Bench (#1772): a destroyed shield generator in the Armada II family keeps absorbing and repairs itself in place.
