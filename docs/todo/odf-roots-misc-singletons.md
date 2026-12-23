# ODF one-off keys per game (group 6 singletons)

## Follow-ups

- [ ] `particleArt` on the micro-organism drain and the psionic disruption beam: the originals draw the model at the target's centre while the drain or the disruption lasts (Armada II family, read from the executables, static); STA64 draws neither yet.
- [x] `initialDistance` on a transwarp drive: the drive's own model (placed that far toward the target point, turned toward it, while the drive lives) is not drawn. (done in #2333: `render/fx/stock_shots.rs`, the transwarp drive arm of the model shots)
- [ ] Fleet Operations transwarp drive: with its target unit gone before the jump the hooks fall back to the weapon's target; STA64 stops the caster without a jump (INTERIM). The entity target itself, followed live until the jump, is done in #2520. No shipped launcher fires at a unit.
- [?] Transwarp drive with no `lifeSpan`: whether the drive's first update, and so the jump, comes in the step it is fired or one step later (STA64: one tick later); and whether a `switchToAttack` follow-up order comes before or after the drive's move order in the original.
- [?] Nanite shot without a target: the original's update length, which sets how fast the accumulating roll speeds up (STA64 takes its sim tick, INTERIM).
- [?] Fleet Operations hooks: a fused ship's `offSound` starts muted while the unit is out of sight and becomes audible once it is seen; STA64 plays it only when the unit is seen as it starts.
- [ ] `m_maxResource` of 0 or less: the original sends such a cargo ship on empty runs; STA64 treats it as no trader (no shipped data does this; what an empty goods delivery pays is not traced).
- [x] #1961 Evolution and Roots select a named tree by its extension. A same-stem tree in another format cannot replace it.
- [ ] `forceInvalidateTarget`: the per-team "invalid as target" mark (set by the ordnance on its target, cleared every frame, read by automatic target choice, the AI's preferred targets, regular fire at an explicit target after the order's frame, and AI automatic specials unless `ignoreValidAsTarget`) is not modelled; it needs a new snapshot record.
- [ ] `lodShift` (Roots): the damage multiplier when the target's shields are below the weapon's base damage, and the AI-owner crew gate on the mark above; waits on the mark.
- [x] Transwarp drive move order: the original aims it along the caster's 3-D front vector; STA64 uses the flat heading at the caster's height (INTERIM). (done: `odf/toggle-transwarp-3d`: the move order goes along the caster's pitched nose, `sta_sim::specials::a2`)
- [ ] Nanite roll: STA64 counts a shot as without a target once the client stops drawing the target unit (fog can do that too); the sim's own target state would be exact.
- [ ] Fused-ship `offSound`: a mission script replacing a unit of a fusing weapon's own class with its fused class would also play the sound.
