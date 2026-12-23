# Tilted background planet spin; ion storm per-node spin (odf/rotation-spin)

## Needs your check

- [?] Bench (#1772), Armada II family: a test-mod `planet_obj` placed tilted on a test map with a large `Rotation`: does its tilt wander as it turns (no fixed axis)?
- [?] Bench: a test-mod ion storm model with a mesh nested under another mesh: does the inner one turn faster than the outer one?

## To do

- [ ] INTERIM: an ion storm mesh node that plays a model animation keeps the animation and does not turn; the order of the original's per-node turn and its animation update is not traced.
- [ ] INTERIM: a background planet the simulation creates (not placed by the map) spins as an upright one: its drawn rotation is a heading only, so a tilt from a script is not carried into its spin.
