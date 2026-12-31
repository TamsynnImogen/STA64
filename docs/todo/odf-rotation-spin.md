# Tilted background planet spin; ion storm per-node spin (odf/rotation-spin)

## To do

- [ ] `spin_mesh_nodes` scans every mesh node's `Added<ModelNode>` tick each frame, also in matches without an ion storm: gate it with `run_if(any_with_component::<NodeSpin>)` (review of #2532).
- [ ] A newly spawned ion storm's mesh nodes show their file pose for one frame: `spin_mesh_nodes` has no order against `turn` in `map/mod.rs`; register `(spin_mesh_nodes, (turn, up_spin)).chain()` so the inserted `Turn` applies the same frame (review of #2532).
