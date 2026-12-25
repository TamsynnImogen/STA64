# Granted weapons: the regeneration without `special`, first wait, class already aboard

## Follow-ups

- [ ] `[FO3 FO4 Roots]` A granted regeneration on a station: STA64 runs it as on a craft (inferred); the measurement did not answer it.
- [ ] `[FO3 FO4 Roots]` A granted regeneration while the weapon system is destroyed or held by an effect: STA64 gives it no trigger, as with weapons switched off (inferred, not measured). Under a cease-fire order it runs on (inferred, not measured).
- [ ] `[FO3 FO4]` The granted regeneration was measured in Roots only; the two others are inferred from the same engine class.
- [ ] `[FO3 FO4 Roots]` A regeneration without `special` that is built into a unit does nothing in STA64; the engine class is the same as the granted one's, so it probably runs too. Check whether any content has one.
- [ ] `[FO3 FO4 Roots]` A granted special used shortly before its grant ends leaves its cooldown behind: the slot is gone, so a save made in that time is refused, and a later slot can take over the wait. Drop the cooldown with the grant and move the later slots down (found by reading the code; comes with the weapon search for granted weapons, #2574).
- [ ] `[FO3 FO4 Roots]` `extraWeapon`, `extraWeaponPercent`, `extraWeaponTime` stay partial until effect objects fire such ordnance and granted cannons and area weapons take part in the weapon search (#2574).
