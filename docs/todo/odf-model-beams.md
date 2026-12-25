# Model beams and in-flight ordnance models (#2333)

## Needs your check

- [?] Tractor beam target hardpoint (#1772): in stock Armada II and Roots (Stock look), fire a tractor beam at a ship and confirm the beam attaches to a target hardpoint on the ship rather than its centre, while a holding beam keeps ending at the target's centre.
- [?] Micro drain and transwarp drive models (#1772): in stock Armada II and Roots (Stock look), fire a micro drain weapon and a transwarp drive and confirm each draws its `shotGeometry` model at unit scale (micro drain flying straight from the firing hardpoint until `lifeSpan` or hit; transwarp drive appearing `initialDistance` ahead of the shooter facing the destination for `lifeSpan`).

## Follow-ups

- [x] Transwarp drive at an object target (#2333): the simulation launches the drive at a target point only, in every profile (`sta_sim::specials::a2` refuses an object target), so the render's two object-target branches are not reached: under the hooks it faces the object's place, in stock Armada II it keeps the shooter's forward (INTERIM, not part of the issue's rule). Establish whether the Fleet Operations hooks let the drive be launched at an object and jump to its place (a simulation rule), then follow it in the simulation and keep or drop the render branches to match. (done: a launcher with `targetLocation` clear fires at an object; the hooks and Native jump to its place at the jump, stock Armada II jumps to the map point nearest the world origin, bug-compatible, and its drive model faces the origin; Armada I refuses; read from the executable and hooks, static)
- [x] Micro drain without a positive `lifeSpan` (#2333): STA64 ends the straight flight after the distance to the target at launch (INTERIM, not part of the issue's rule); establish what the engine shows then. Fixed (read from the executable, static): without the key the shot has no time limit and is drawn until its hit; a `lifeSpan` that gives no tick expires it at its first update, so nothing is drawn and the sim drains nothing.
