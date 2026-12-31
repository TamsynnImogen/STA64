# validTargets: weapons skip the classes their table leaves out (PR #2561)

## Follow-ups

- [ ] The ordnance defence under Fo3 stays closed: the profile runs without `pd_energy`, so its stock laser toggle has to be kept apart first. Continues `later-fo-hook-keys-in-every-fo-profile-1762-wp-fo-hook-keys.md`.
- [ ] Low: bullets of the pulse-phaser class fly as torpedoes in STA64, so a Fleet Operations ordnance defence judges them as torpedoes (by their target's side); the hooks judge them by the firing side as artillery rounds in Roots, and pass over them in Evolution (static). Missing: the content does not tell this bullet class from a torpedo yet.
- [ ] Low: an artillery round starts at its craft's centre in STA64, in the original at the firing node; Roots' ordnance defence meets it that much sooner or later.
- [ ] `regularWeaponDelay` and a point defence with a numbered fire cycle (Roots): whether the hold reaches that cycle is not read; STA64 leaves it out.
- [x] `regularWeaponDelay` and Armada I's point defence: whether its reload takes the hold is not read; STA64 leaves it out. (checked: the laser has no reload, read from the executable, static)
