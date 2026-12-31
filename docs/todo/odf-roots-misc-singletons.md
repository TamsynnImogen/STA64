# ODF one-off keys per game (group 6 singletons)

## Follow-ups

- [ ] `particleArt` on the micro-organism drain and the psionic disruption beam: the originals draw the model at the target's centre while the drain or the disruption lasts (Armada II family, read from the executables, static); STA64 draws neither yet.
- [x] `initialDistance` on a transwarp drive: the drive's own model (placed that far toward the target point, turned toward it, while the drive lives) is not drawn. (done in #2333: `render/fx/stock_shots.rs`, the transwarp drive arm of the model shots)
- [?] Fleet Operations hooks: a fused ship's `offSound` starts muted while the unit is out of sight and becomes audible once it is seen; STA64 plays it only when the unit is seen as it starts.
- [x] #1961 Evolution and Roots select a named tree by its extension. A same-stem tree in another format cannot replace it.
- [x] Transwarp drive move order: the original aims it along the caster's 3-D front vector; STA64 uses the flat heading at the caster's height (INTERIM). (done: `odf/toggle-transwarp-3d`: the move order goes along the caster's pitched nose, `sta_sim::specials::a2`)
- [ ] Nanite roll: STA64 counts a shot as without a target once the client stops drawing the target unit (fog can do that too); the sim's own target state would be exact.
