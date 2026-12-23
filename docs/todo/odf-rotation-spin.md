# Tilted background planet spin; ion storm per-node spin (odf/rotation-spin)

## Needs your check

- [?] Bench (#1772), Armada II family: a test-mod `planet_obj` placed tilted on a test map with a large `Rotation`: does its tilt wander as it turns (no fixed axis)?
- [?] Bench: a test-mod ion storm model with a mesh nested under another mesh: does the inner one turn faster than the outer one?

## To do

- [ ] INTERIM: an ion storm mesh node that plays a model animation keeps the animation and does not turn; the order of the original's per-node turn and its animation update is not traced.
- [ ] INTERIM: a background planet the simulation creates (not placed by the map) spins as an upright one: its drawn rotation is a heading only, so a tilt from a script is not carried into its spin.
- [ ] `spin_mesh_nodes` scans every mesh node's `Added<ModelNode>` tick each frame, also in matches without an ion storm: gate it with `run_if(any_with_component::<NodeSpin>)` (review of #2532).
- [ ] A newly spawned ion storm's mesh nodes show their file pose for one frame: `spin_mesh_nodes` has no order against `turn` in `map/mod.rs`; register `(spin_mesh_nodes, (turn, up_spin)).chain()` so the inserted `Turn` applies the same frame (review of #2532).
- [?] Background planet cadence: STA64 steps the tilted spin once per sim tick; if the original steps it per drawn frame by that frame's game seconds, the wander path differs slightly (second order in the step). Check the planet's update cadence with the ion storm bench question.
