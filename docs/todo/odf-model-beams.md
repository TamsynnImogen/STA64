# Model beams and in-flight ordnance models (#2333)

## Needs your check

- [?] Tractor beam target hardpoint (#1772): in stock Armada II and Roots (Stock look), fire a tractor beam at a ship and confirm the beam attaches to a target hardpoint on the ship rather than its centre, while a holding beam keeps ending at the target's centre.
- [?] Micro drain and transwarp drive models (#1772): in stock Armada II and Roots (Stock look), fire a micro drain weapon and a transwarp drive and confirm each draws its `shotGeometry` model at unit scale (micro drain flying straight from the firing hardpoint until `lifeSpan` or hit; transwarp drive appearing `initialDistance` ahead of the shooter facing the destination for `lifeSpan`).

## Follow-ups

- [ ] Transwarp drive at an object target (#2333): the simulation launches the drive at a target point only, in every profile (`sta_sim::specials::a2` refuses an object target), so the render's two object-target branches are not reached: under the hooks it faces the object's place, in stock Armada II it keeps the shooter's forward (INTERIM, not part of the issue's rule). Establish whether the Fleet Operations hooks let the drive be launched at an object and jump to its place (a simulation rule), then follow it in the simulation and keep or drop the render branches to match.
- [ ] Micro drain without a positive `lifeSpan` (#2333): STA64 ends the straight flight after the distance to the target at launch (INTERIM, not part of the issue's rule); establish what the engine shows then.
- [ ] Clean-room nit: the model names in the new `stock_shots_tests.rs` tests follow the stock naming pattern; rename them to plainly invented names.
- [ ] Nit: the doc line of `ModelFlight::TargetLerp` in `stock_shots.rs` names one class as its default; it is the flight of every model shot that is neither the micro drain nor the transwarp drive.
