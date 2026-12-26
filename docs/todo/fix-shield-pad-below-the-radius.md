# Where the class radius is still not used (fix/shield-pad-below-the-radius)

The class radius is the largest radius of the shield ellipsoid the engine fits to the model, `shieldPad` included. All lines: Armada II family, the original read from the executable, static, unless a line says otherwise. Open uses recorded elsewhere: the death explosion and its ring (`later-save-screens-conversion-front-end-and-explosion-wave.md`), the shot director's framing and fire gap (`later-shot-director-cursor-table-menu-button-and-warp-switch.md`) and the craft's side of a contact with a station (`fix-path-station-shapes.md`).

- [ ] The goal of a move onto a stopped object is taken off it by the model circles from the model origins (`avoid/goal.rs`); the original uses both class radii. Switch it together with the push between craft (`docs-craft-push-accepted-difference.md`), then delete the row in `docs/DIFFERENCES.md`.
- [ ] A ship counts a point of its route as reached within its model circle plus a margin (`waypoint_radius`, `kinematics.rs` and `nav/mod.rs`); the original takes the class radius plus the same margin. `pathLeadDistance` hides most of it.
- [ ] The ring of an orbital station is laid out by the planet's model circle (`production/orbit.rs`); the original takes the class radius.
- [ ] A mission script's `GetAttackLocation` (`sta_mission`, `api/a2/orders.rs`) measures by the model circle; the original takes the class radius.
- [ ] The point a missed special shot flies on to (`specials/a2/order.rs`) lies past the target by its model circle; the original takes the class radius.
- [ ] The object under the pointer is picked by a size from the model's box (`sta64_ui`, `input/hover.rs`); the original takes the class radius.
- [ ] Not checked: whether an object's ambient sound uses the class radius in the original.
- [ ] Not checked for every object: the original shows very large objects as soon as any part of them is seen, for objects of one kind only and by the class radius (`fog.rs`, `fog_objects.rs`).
- [ ] A negative `shieldPad` that takes away more than the ellipsoid's largest radius: the original takes the class radius below zero and uses that sign everywhere, in the reach of weapons and specials as in docks, wormholes, colonizing and repair (and mirrors the shield, Armada I too). STA64 keeps it just above zero on purpose, since its ships steer round objects (row in `docs/DIFFERENCES.md`). The reach alone could take the sign once it has a value of its own beside the class radius; the attack approach and the missile detonator must then agree with it.
