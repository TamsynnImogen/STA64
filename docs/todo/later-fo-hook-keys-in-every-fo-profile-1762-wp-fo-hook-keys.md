# Later: Follow-ups from the FO hook keys in every FO profile (#1762, wp/fo-hook-keys-all-fo, 2026-12-11)

- [ ] Cannon cycle under Fo3 and Fo4 (combat claim #883): Bench (#1772): compare the Dominion War hook's cannon cycle with Evolution's, and give Fo3 its own rule in `combat/weapons.rs`.
- [ ] Cannon target keys under Fo3 and Fo4 (combat claim #883): `usePrimaryTarget` and the other cannon target keys are now read in every FO profile; `combat/cannon_targets.rs` applies them under FleetOps4 only.
- [ ] Fleet Operations point defence under Fo3 and Fo4 (combat claim #883): `validTargets` is read everywhere; the FO ordnance-defence path in `combat/pd.rs` runs under FleetOps4 only.
- [ ] `HardpointShift` reset event (combat claim #883): the muzzle choice now runs in every FO profile; the shift reset in `combat/weapons.rs` stays FleetOps4-only.
- [ ] Fo3 rank rule (derived): the 3.x hook reads every rank key, but its award and promotion routine was not compared with Evolution's; STA64 applies the Evolution rule. Bench (#1772): a Dominion War kill awards `worthXP` and promotes at `nextrankXP`.
- [x] `destroyMeWithResearchStation` under Fo4: the Roots hook stores it in the same field with the same consumers, so Fo4 reads it (#1803). `preferredSelect`: see `docs/todo/fo-hook-leftovers.md`.
- [x] `extraWeaponTimerReset` and `boardingCrewSubtract` under Fo3 (not traced): the 3.x hook has no string for either; STA64 keeps the Evolution defaults. Trace what the 3.x uni-ordnance routine does in their place. (matches: Under 3.x a re-hit with an extra weapon always keeps the longer of the remaining and the new time (there is no key to switch it), and the boarding-subtract flag is read under its misspelt 3.x name `boardingCrewSubstract`. STA64 does both under Fo3; read from the executable, static)
- [x] Fighter tether, allied repair upgrades, build-yard rule and the FO cease-fire edit: every FO profile (#1803); the AI yard-research rule in `tech.rs` stays FleetOps4-only (see `docs/todo/fo-hook-leftovers.md`).
- [x] Gift menu under Fo3 and Fo4 and the `lib.rs` victory re-check shortcuts: every FO profile (#1803), with the 3.x hook's own gift key spellings under Fo3.
