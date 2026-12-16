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
- [ ] `[FO]` Mount each layer's application-folder copy (Fleet Operations 3.x and 4: the per-user AppData folder; Roots: the settings folder in the install) as a loose root that ranks below that layer's install files and its `odf.fpq`, and above the next layer down. (fix: The hook rule as written is confirmed. "Primary root" is the install folder: each layer (the base game and each mod) has a second loose root in the game's per-user application folder. In Fleet Operations 4 that is a folder under the user's AppData; Roots moves it to a settings folder inside the install. Within one layer, loose install files rank first, then the layer's `odf.fpq`, then the application-folder copy. Mods rank above the base by load order, child first; the priorities are a unique load counter, so two mods never tie. `sta_vfs` matches the name folding, mod over base, the child-first chain and loose over packed. It mounts no application-folder root, so a file a player or mod tool puts in that folder is never read; read from the executable, static) (partly done in odf-content-loading-sweep: Roots: `Vfs::mount_roots_app_copies` in `crates/sta_vfs/src/lib.rs`, called by `sta_content::profile::mount_install` for Fo4, mounts a mod's settings-folder copy; test `roots_application_folder_copies_rank_last_within_their_layer`; left: the Fleet Operations 3.x and 4 per-user AppData copy (per user and per profile; follow-up in docs/todo/odf-content-loading-sweep.md))
- [ ] `[FO]` Producer queue accounting (start, cancel, finish, tech check at
  start): compare with SIM-08/20/33 and file only the differences.
