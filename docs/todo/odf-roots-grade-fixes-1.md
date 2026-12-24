# Roots ODF grades corrected, with fixes for the small ones

Keys an audit found graded "yes" for Roots although a rule its data reaches is missing. Each key's note in `docs/data/odf/` states the original's rule and its evidence.

## Follow-ups

- [ ] `extraWeapon`, `extraWeaponPercent`, `extraWeaponTime`, `hitMode`, `hitCloaked`, `hitInvalid`: Roots data uses them on effect objects (class `u_ball_obj`), whose weapons STA64 never fires (#2250). The same objects carry `damageMode`, `disableWeapons*`, `fireModifier` and `hitChanceMod` users.
- [ ] `extraWeapon`: a gained regeneration or area weapon without `special` gets no special rule in STA64, so it does nothing even once it is granted.
- [ ] `hitMode`: STA64 also requires the target to be in the owner's sight; the hook's test does not (read from the Roots hook, static).
- [ ] `hitCondition` of 3 and up in Roots: relation and damage tests, a different table for the area cannon and the area missile (static). Bench one shipped area missile first: the static table does not fit its target flags.
- [ ] `hotkeyLabel` in Roots: build keys from the input map's `bc_` controls (see also `odf-special-hotkeys.md`), and the label at the end of a special-weapon button's text.
- [ ] `special`: launcher and ordnance pairs STA64 does not know have no button, order or computer use: an area missile with a holo-emitter ordnance, a Fleet Operations cannon with an ultritium beam, a plain launcher with a uni torpedo, an area missile with an energy converter.
- [ ] `specialEnergyCost` in Roots: regular shots need and spend it too; only effect objects have such weapons in Roots data (#2250).
- [ ] `showRange`, `visibleRange`: the range ring for the weapon icons of the selected-unit panel.
- [ ] `shieldPad`: the padded radius as the one collision radius (rule and grade: `odf-i3-flight-model.md`).
- [ ] `replacementKeepName`: hand on a name drawn from `possibleCraftNames` (see also `craft-names.md`).
- [ ] `replacementRegisterAsNew`, `replacementCreationType`: the Admiral's Log follows replacements, with the origin the key names.
- [ ] `replacementMaintainOrders`: decommission, colonize, tactical attacks, priority repair, the chosen moon and the legs after a wormhole gate are lost.
- [ ] `retreatStrength` under the Fleet Operations hooks: the recorded shields while the generator is off, the idle test once on stopping, and the retreat point (see also `odf-crew-retreat.md`).
- [ ] `clearsFog = 0`: the owner's own team does not see the object unless another scanner does (read from the hooks, static; not measured). STA64 always shows an owner its own objects.
- [ ] `clearsFog` on craft in Roots is static only, and whether effect objects are blind in stock Armada II, FO 3.x and FO 4 was not measured; STA64 gives them their `rangeScan` there (under the hooks unless `clearsFog = 0`).
- [ ] `spriteDuration`, `shotDelay`, `switchToAttack` in Roots: not settled by the audit (which duration a shared sprite takes; a new craft's special shows ready though its timer runs; what a craft does after a ramming hit).
- [ ] `overrideSubSystem` left out: under the hooks a running weapon without the key also goes off once and stays off when the weapons go down. STA64's point defence without the key only pauses and works again when they return, and its button can be pressed meanwhile; in stock Armada II the switch-off is the same (read from the hooks and the executable, static).
- [ ] `registerTargetHit = 0`: an explosion's hit goes another way in the hooks and is registered all the same (read from the hooks, static); STA64 goes by the weapon alone. Not read either: whether a mission fleet's own hit memory, the computer player's point-defence switching and the battle music follow the key.
- [ ] `planetCrewAccumulationModifier = 0` in Roots: the cargo label with the resource's other name, once STA64 draws that label.
