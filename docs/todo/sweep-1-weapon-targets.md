# validTargets: weapons skip the classes their table leaves out (PR #2561)

## Needs your check

- [?] Roots: order a craft whose only weapon has a `validTargets` table at a class the table leaves out. It takes the order, closes in and does not fire, as the original's code says; not seen on a bench.
- [?] Roots, with a test weapon whose `validTargets` lists a torpedo: a switched-on ordnance defence shoots at such torpedoes one at a time, with its `shotDelay` between them. The shipped ordnance defence lists artillery rounds only, so today it shoots at nothing (see below).

## Follow-ups

- [ ] `validTargets`: mining and colonizing beams (`economy/beam_window.rs`, `colony/beam.rs`) do not ask it. Shipped Roots data does not show the gap: its miners' tables allow every node they can mine, and no colonizing beam has a table (read from data).
- [ ] `validTargets`, low: an order for the tech-assimilation weapon on a target the table leaves out is used up in the original (executable, static); STA64 keeps it like every other special's.
- [ ] `validTargets`, low: an engineering team ordered at a craft its table leaves out does nothing and drops the order; the original keeps the order (executable, static).
- [ ] The ordnance defence under Fo3 stays closed: the profile runs without `pd_energy`, so its stock laser toggle has to be kept apart first. Continues `later-fo-hook-keys-in-every-fo-profile-1762-wp-fo-hook-keys.md`.
- [ ] Roots' ordnance defence does not shoot down artillery rounds, and the shipped Roots data lists nothing else, so the class is idle in ordinary play. Before, STA64 ran it as the stock laser and it shot every torpedo, which was wrong too. The hook takes the engine's unguided rounds besides torpedoes and leaves out the rounds of an ally; they have no target to test (hook and executable, static; the table read from data). `Pd::fleet_ops_scan` sees only `Weapons::shots`; artillery rounds fly in `specials.a2.shots` (`launch_stock_artillery`), which keep the aim point and arrival tick but no launch point, so the scan needs the round's position (a saved field) and its own pass.
- [ ] Roots' ordnance defence, low: an owner without special energy never switches it off (hook, static); not built.
- [ ] `validTargets`, low: a regular artillery weapon aimed at an object does not ask the table in STA64; by the static reading the original asks it for every weapon's shot at an object. No shipped Roots artillery weapon has a table (read from data).
- [ ] `validTargets`, low: the engine also reads rows written on the key's own line, and a row without a number as zero (executable, static); `sta_content::weapon::lookup` drops both, for every key it reads.
- [ ] `regularWeaponDelay` and a point defence with a numbered fire cycle (Roots): whether the hold reaches that cycle is not read; STA64 leaves it out.
- [ ] `regularWeaponDelay` and Armada I's point defence: whether its reload takes the hold is not read; STA64 leaves it out.
