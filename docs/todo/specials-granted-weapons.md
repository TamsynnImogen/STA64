# Granted weapons: the regeneration without `special`, first wait, class already aboard

## Follow-ups

- [ ] `[FO3 FO4 Roots]` A regeneration without `special` that is built into a unit does nothing in STA64; the engine class is the same as the granted one's, so it probably runs too. Check whether any content has one.
- [ ] `[FO3 FO4]` `extraWeapon`, `extraWeaponPercent`, `extraWeaponTime` (Roots: done) stay partial until the missing ordnance effects are in and the limits in `docs/todo/combat-granted-cannons.md` are gone.
- [ ] `[FO3 FO4 Roots]` `transferExtraWeapons`: the engine's add routine also keeps the replacement below its own class's `maxExtraWeapons`; STA64 carries every given weapon over (read from the executable, static).
