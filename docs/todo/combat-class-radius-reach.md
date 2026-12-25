# Weapons and attacks reach by the class radius (combat/class-radius-reach)

- [?] Bench, stock Armada II: a ship with a short-range weapon against a station whose shield ellipsoid lies far off the model origin, from two opposite sides (settles that reach is measured from the ellipsoid's middle; now read from the executable, static).
- [ ] Nine of the largest ships do not fit round a small target: the outer ones never get into reach while the front row stands. Decide whether a ship in the second row should look for a free side or the front row should close up.
- [x] Ramming (Fleet Operations, Roots; `specials/fleet_ops4.rs`, `step_ram`) still counts hull circles for the moment of contact. Read in the hooks which radius they take; until then `shieldPad` stays partial. (done in #2796: the hooks' ram has no contact test; it strikes at the weapon's `range` plus both class radii)
