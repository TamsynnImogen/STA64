# validTargets: weapons skip the classes their table leaves out (PR #2561)

## Needs your check

- [?] Roots: order a craft whose only weapon has a `validTargets` table at a class the table leaves out. It takes the order, closes in and does not fire, as the original's code says; not seen on a bench.
- [?] Roots: a switched-on ordnance defence shoots at incoming torpedoes one at a time, with its `shotDelay` between them.

## Follow-ups

- [ ] `validTargets`: mining and colonizing beams (`economy/beam_window.rs`, `colony/beam.rs`) do not ask it.
- [ ] `validTargets`, low: an order for the tech-assimilation weapon on a target the table leaves out is used up in the original (executable, static); STA64 keeps it like every other special's.
- [ ] `validTargets`, low: an engineering team ordered at a craft its table leaves out does nothing and drops the order; the original keeps the order (executable, static).
- [ ] The ordnance defence under Fo3 stays closed: the profile runs without `pd_energy`, so its stock laser toggle has to be kept apart first. Continues `later-fo-hook-keys-in-every-fo-profile-1762-wp-fo-hook-keys.md`.
- [ ] Roots' ordnance defence, two rules read but not built: it also takes a second kind of ordnance, and an owner without special energy never switches it off (hook, static).
- [ ] `regularWeaponDelay` and a point defence with a numbered fire cycle (Roots): whether the hold reaches that cycle is not read; STA64 leaves it out.
- [ ] `regularWeaponDelay` and Armada I's point defence: whether its reload takes the hold is not read; STA64 leaves it out.
