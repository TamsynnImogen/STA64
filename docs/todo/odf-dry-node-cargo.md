# Freighter cargo at a dry node (odf/dry-node-cargo)

## Needs your check

- [?] Bench (#1772), stock Armada II: a freighter mining a small node of one resource with only a node of another resource left nearby, hold partly full when its node runs dry: it should head for the other node with an empty hold, not go home. Read from the executable, not run on the bench.

## Follow-ups

- [x] Roots, a loaded freighter whose node runs dry with no node left to pick: Roots' replacement mining step docks at the freighter's remembered station when that station is still valid, and otherwise stops with the load aboard; STA64 sends the cargo home to the nearest station that takes it (read from the executable, static; not measured) (#1731). (done in odf/roots-dry-no-node: without a remembered station, which STA64 never sets, a Roots freighter stops with the load aboard; `stops_loaded_without_node` in `crates/sta_sim/src/economy/node_choice.rs`; tests `a_roots_freighter_whose_node_runs_dry_with_no_node_left_stops_with_its_load`, `a_loaded_roots_freighter_told_to_mine_with_no_node_anywhere_stops_with_its_load`; the remembered-station branch is a follow-up in `docs/todo/odf-roots-dry-no-node.md`)
