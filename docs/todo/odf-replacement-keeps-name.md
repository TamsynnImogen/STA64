# A ship that is replaced or upgraded keeps its name (PR #2620)

## Needs your check

- [x] [FO3 FO4 Roots] Swap a ship with a drawn name by a weapon with `replacementKeepName` 1: the name stays, once with the name in the new class's list and once without it. Bench (#1772). (measured in Roots: the name stays in both cases, as STA64 has it)

## Follow-ups

- [x] [FO3 FO4 Roots] What a mission's scripted shot does when its subject is replaced. (measured in Roots: it stays at the old craft's last place, with `replacementKeepName` or without; STA64 does the same, docs/behaviour-changes/sim-map-craft-names.md. Only the tactical view goes on with the new craft, with the key)
- [ ] [FO3 FO4 Roots] What a single-use yard's product is called was not read; STA64 lets it draw its own name.
- [x] [FO3 FO4 Roots] What the hooks draw for `logoFileNames` on a craft whose name is no entry of its class's list was not read; STA64 draws nothing. (settled: the hooks apply no texture of that list, docs/data/odf/logofilenames.toml)
- [x] [FO3 FO4 Roots] A craft made earlier in the same tick has not drawn its name yet (`carried_craft_name` in `crates/sta_sim/src/craft_names.rs`): if it is promoted or replaced in that tick, for example a replacement without `replacementKeepName` whose carried experience is enough for the next rank, it hands on an empty name and the new craft stays without one. Let `exchange_vessel` and `execute_replacement` call `assign_craft_names` before they read the name, with a test. (done: `handed_on_craft_name`)
