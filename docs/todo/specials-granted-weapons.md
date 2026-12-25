# Granted weapons: the regeneration without `special`, first wait, class already aboard

## Follow-ups

- [ ] `[FO3 FO4 Roots]` A granted regeneration on a station: STA64 runs it as on a craft (inferred); the measurement did not answer it.
- [ ] `[FO3 FO4 Roots]` A granted regeneration while the weapon system is destroyed or held by an effect, or on a unit whose cloak does not let the weapon fire: STA64 gives it no trigger, as with weapons switched off (inferred, not measured). Under a cease-fire order it runs on (inferred, not measured).
- [ ] `[FO3 FO4]` The granted regeneration was measured in Roots only; the two others are inferred from the same engine class.
- [ ] `[FO3 FO4 Roots]` A regeneration without `special` that is built into a unit does nothing in STA64; the engine class is the same as the granted one's, so it probably runs too. Check whether any content has one.
- [ ] `[FO3 FO4]` `extraWeapon`, `extraWeaponPercent`, `extraWeaponTime` (Roots: done) stay partial until the ordnance effects of #2573 are in and the limits in `docs/todo/combat-granted-cannons.md` are gone (#2574).
- [ ] `[FO3 FO4 Roots]` `transferExtraWeapons`: the engine's add routine also keeps the replacement below its own class's `maxExtraWeapons`; STA64 carries every given weapon over (read from the executable, static).
