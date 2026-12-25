# Roots ODF grades corrected, with fixes for the small ones

Keys an audit found graded "yes" for Roots although a rule its data reaches is missing. Each key's note in `docs/data/odf/` states the original's rule and its evidence.

## Follow-ups

- [ ] `extraWeapon`, `extraWeaponPercent`, `extraWeaponTime`, `hitMode`, `hitCloaked`, `disableWeaponsPercent`, `disableWeaponsTime`, `fireModifier` (FO 3.x, FO 4 and Roots) and `hitInvalid`, `hitChanceMod` (Roots): the data uses them on effect objects (class `u_ball_obj`) too. Those fire now; what is left is ordnance that makes an object or drives a special effect (#2573) and the search of a gained weapon (#2574).
- [ ] `extraWeapon`: a gained area weapon without `special` does nothing in STA64 even once it is granted (the regeneration is done: `specials::fleet_ops4`, specials/granted-weapons).
- [x] `hitCondition` of 3 and up: a table each for the area cannon and the area missile (done: `combat::hit_condition`, combat/hit-condition; measured).
- [x] `hotkeyLabel` in Roots: the build keys come from the input map's `bc_` controls, and a special-weapon button's text ends with the label.
- [x] `special`: launcher and ordnance pairs STA64 does not know have no button, order or computer use: an area missile with a holo-emitter ordnance, a Fleet Operations cannon with an ultritium beam, a plain launcher with a uni torpedo, an area missile with an energy converter. (split into one line per group in docs-special-grade)
- [x] `showRange`, `visibleRange` under the Fleet Operations hooks: the ring for the weapon icons of the selected-unit panel, each craft's own matching weapon (none for a craft without it), a `visibleRange` of zero or below as written, and the fixed colours (read from the hooks, static). (done in #2638: `ui/hud/stock/range_rings.rs` and its tests)
- [ ] `shieldPad` in the Armada II family: the engine's fitted and padded radius as the object's one radius, use by use and never in one go; the fit matters more than the pad. Formation spacing was tried and is an accepted difference for now (docs/DIFFERENCES.md; the retry is in `movement-formation-place-at-map-edge.md`); the push between craft is done; next weapon reach, docks and the other reaches (rule and grade: `odf-i3-flight-model.md`). Not the planner and steering body: that stays STA64's own (accepted, ADR 0011 G11).
- [x] `replacementRegisterAsNew`, `replacementCreationType`: the Admiral's Log follows replacements, with the origin the key names. (done in replacement-log)
- [x] `replacementMaintainOrders`: decommission, colonize, tactical attacks, priority repair, the chosen moon and the legs after a wormhole gate are lost. (done: `sta_sim` `replacement/orders.rs`; the original picks a new moon and ends at the gate too)
- [x] `clearsFog = 0`: the owner's own team does not see the object unless another scanner does. (done: `sta_sim` `sensors.rs`, `Seer::shown_to_owner`; static, not measured)
- [ ] `clearsFog = 0` on anything but a Roots effect object: that it clears no live fog but still uncovers explored ground is static only; check both on the bench with a craft. Whether effect objects are blind in stock Armada II, FO 3.x and FO 4 was not measured either; STA64 gives them their `rangeScan` there.
- [ ] `spriteDuration`, `switchToAttack` in Roots: not settled by the audit (which duration a shared sprite takes; what a craft does after a ramming hit).
- [ ] `overrideSubSystem` left out: under the hooks a running weapon without the key also goes off once and stays off when the weapons go down. STA64's point defence without the key only pauses and works again when they return, and its button can be pressed meanwhile; in stock Armada II the switch-off is the same (read from the hooks and the executable, static).
- [x] `registerTargetHit = 0`: not read whether the computer player's point-defence switching and the battle music follow the key. (done: point defence follows it, read from the executable and the hooks, static, combat/registered-hits; the battle music is STA64's own and counts such hits all the same)
- [x] `planetCrewAccumulationModifier = 0` in Roots: the cargo label shows the resource's other name.
