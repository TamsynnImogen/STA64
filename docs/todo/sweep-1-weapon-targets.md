# validTargets: weapons skip the classes their table leaves out (PR #2561)

## Needs your check

- [?] Roots: order a craft whose only weapon has a `validTargets` table at a class the table leaves out. It takes the order, closes in and does not fire, as the original's code says; not seen on a bench.
- [?] Roots: a switched-on ordnance defence shoots hostile artillery rounds down on their way, one at a time with its `shotDelay` between them, and the round vanishes without an explosion.

## Follow-ups

- [ ] `validTargets`: mining and colonizing beams (`economy/beam_window.rs`, `colony/beam.rs`) do not ask it. Shipped Roots data does not show the gap: its miners' tables allow every node they can mine, and no colonizing beam has a table (read from data).
- [ ] `validTargets`, low: an order for the tech-assimilation weapon on a target the table leaves out is used up in the original (executable, static); STA64 keeps it like every other special's.
- [ ] `validTargets`, low: an engineering team ordered at a craft its table leaves out does nothing and drops the order; the original keeps the order (executable, static).
- [ ] The ordnance defence under Fo3 stays closed: the profile runs without `pd_energy`, so its stock laser toggle has to be kept apart first. Continues `later-fo-hook-keys-in-every-fo-profile-1762-wp-fo-hook-keys.md`.
- [ ] Low: bullets of the pulse-phaser class fly as torpedoes in STA64, so a Fleet Operations ordnance defence judges them as torpedoes (by their target's side); the hooks judge them by the firing side as artillery rounds in Roots, and pass over them in Evolution (static).
- [ ] Low: an artillery round starts at its craft's centre in STA64, in the original at the firing node; Roots' ordnance defence meets it that much sooner or later.
- [ ] Low: Armada I's reader of tables with rows is not read; STA64 reads them there as in the Armada II family. No table of the installed game has a case where the two could differ (read from data).
- [ ] Low: `sta_content::weapon::lookup` skips a table row that lacks its closing quote, now without a warning (it warned before). The engine pairs the quotes over the whole value (executable, static), so such a row probably shifts the rows after it as well; installed Evolution `hitChance` tables have such rows. Give the warning back and check what the engine makes of the rows behind it.
- [ ] Roots' ordnance defence, low: an owner without special energy never switches it off (hook, static); not built.
- [ ] `regularWeaponDelay` and a point defence with a numbered fire cycle (Roots): whether the hold reaches that cycle is not read; STA64 leaves it out.
- [ ] `regularWeaponDelay` and Armada I's point defence: whether its reload takes the hold is not read; STA64 leaves it out.
