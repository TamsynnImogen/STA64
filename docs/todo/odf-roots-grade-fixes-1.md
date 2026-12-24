# Roots ODF grades corrected, with fixes for the small ones

Keys an audit found graded "yes" for Roots although a rule its data reaches is missing. Each key's note in `docs/data/odf/` states the original's rule and its evidence.

## Follow-ups

- [ ] `extraWeapon`, `extraWeaponPercent`, `extraWeaponTime`, `hitMode`, `hitCloaked`, `damageMode`, `disableWeaponsPercent`, `disableWeaponsTime`, `fireModifier` (FO 3.x, FO 4 and Roots) and `hitInvalid`, `hitChanceMod` (Roots): the data uses them on effect objects (class `u_ball_obj`) too, whose weapons STA64 never fires (#2250).
- [ ] `extraWeapon`: a gained regeneration or area weapon without `special` gets no special rule in STA64, so it does nothing even once it is granted.
- [ ] `hitMode`: STA64 also requires the target to be in the owner's sight; the hook's test does not (read from the Roots hook, static).
- [x] `hitCondition` of 3 and up: a table each for the area cannon and the area missile (done: `combat::hit_condition`, combat/hit-condition; measured).
- [x] `hotkeyLabel` in Roots: the build keys come from the input map's `bc_` controls, and a special-weapon button's text ends with the label.
- [x] `special`: launcher and ordnance pairs STA64 does not know have no button, order or computer use: an area missile with a holo-emitter ordnance, a Fleet Operations cannon with an ultritium beam, a plain launcher with a uni torpedo, an area missile with an energy converter. (split into one line per group in docs-special-grade)
- [ ] `specialEnergyCost` in Roots: regular shots need and spend it too; only effect objects have such weapons in Roots data (#2250).
- [x] `showRange`, `visibleRange` under the Fleet Operations hooks: the ring for the weapon icons of the selected-unit panel, each craft's own matching weapon (none for a craft without it), a `visibleRange` of zero or below as written, and the fixed colours (read from the hooks, static). (done in #2638: `ui/hud/stock/range_rings.rs` and its tests)
- [ ] `shieldPad` in the Armada II family: the engine's fitted and padded radius as the object's one radius, use by use and never in one go; the fit matters more than the pad. Formation spacing is done; next the push between craft, then weapon reach, docks and the other reaches (rule and grade: `odf-i3-flight-model.md`). Not the planner and steering body: that stays STA64's own (accepted, ADR 0011 G11).
- [x] `replacementRegisterAsNew`, `replacementCreationType`: the Admiral's Log follows replacements, with the origin the key names. (done in replacement-log)
- [x] `replacementMaintainOrders`: decommission, colonize, tactical attacks, priority repair, the chosen moon and the legs after a wormhole gate are lost. (done: `sta_sim` `replacement/orders.rs`; the original picks a new moon and ends at the gate too)
- [ ] `clearsFog = 0`: the owner's own team does not see the object unless another scanner does (read from the hooks, static; not measured). STA64 always shows an owner its own objects.
- [ ] `clearsFog = 0` on anything but a Roots effect object: that it clears no live fog but still uncovers explored ground is static only; check both on the bench with a craft. Whether effect objects are blind in stock Armada II, FO 3.x and FO 4 was not measured either; STA64 gives them their `rangeScan` there.
- [ ] `spriteDuration`, `switchToAttack` in Roots: not settled by the audit (which duration a shared sprite takes; what a craft does after a ramming hit).
- [ ] `overrideSubSystem` left out: under the hooks a running weapon without the key also goes off once and stays off when the weapons go down. STA64's point defence without the key only pauses and works again when they return, and its button can be pressed meanwhile; in stock Armada II the switch-off is the same (read from the hooks and the executable, static).
- [ ] `registerTargetHit = 0`: an explosion's hit goes another way in the hooks and is registered all the same (read from the hooks, static); STA64 goes by the weapon alone, so such a blast draws no distress call or voice. Not read either: whether a mission fleet's own hit memory, the computer player's point-defence switching and the battle music follow the key.
- [x] `planetCrewAccumulationModifier = 0` in Roots: the cargo label shows the resource's other name.
