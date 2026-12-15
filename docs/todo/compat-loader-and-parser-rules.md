# Backward compatibility gaps (Armada I, Armada II, Fleet Operations): Loader and parser rules

- [ ] `[A1 A2 FO]` Class defaults: each object class has defaults that apply when
  an ODF omits a key. Audit STA64's defaults class by class.
- [x] `[A2]` Subsystem key families built from the subsystem name: (done: crates/sta64/src/render/fx/repair_sparks.rs)
  `<system>SparkTime` is unread (`HitPoints`, `HitPercent`, `RepairTime`,
  `CrewLoss` and `TargetHardpoints` are read).
- [ ] `[A1 A2]` Physics cascade: Armada I movement keys come from the shared
  physics file first, then the ship ODF; Armada II reads 48 keys in the same
  order. Check `sta_content` applies that order per profile.
- [ ] `[A1 A2]` the install's sound event table (ODF and DAT forms): sounds and `SoundPriority` are parsed;
  `Marker` (radius, shrink, time, colour) and `Text` lines are not.
- [ ] `[A1 A2 FO]` Table values (`"name" value` rows after a key): check a reader
  for each of `hitChance`, `damageBase`, `possibleCraftNames`,
  `<system>TargetHardpoints`, `weaponHardpoints#`, `commandHotkeys`,
  `commandNames`; `[FO]` `validTargets`, `disable<System>Percent/Time`,
  `repairRate`, `beneficialBuild`, `supplyClasses`, `drainSpecialEnergyPercent`.
- [ ] `[A2]` Starfield ODF keys `bstar.#`, `mstar.#`, `cstar.#` and their `.scale`
  forms are built at run time; check a reader exists.
- [ ] `[FO]` Virtual directories and file precedence (`docs/NATIVE_FEATURES.md`
  row is `todo`, no WORKPLAN row). Rule read from the hook: entries order by
  name (ASCII case fold), then owning mod (an entry with a mod before one
  without; two mods by priority), then primary root, then loose before packed.
  Two different mods of equal priority have no tie-break. Compare with `sta_vfs`.
- [ ] `[FO]` Producer queue accounting (start, cancel, finish, tech check at
  start): compare with SIM-08/20/33 and file only the differences.
