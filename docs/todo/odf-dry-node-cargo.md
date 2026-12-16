# Freighter cargo at a dry node (odf/dry-node-cargo)

## Needs your check

- [?] Bench (#1772), stock Armada II: a freighter mining a small node of one resource with only a node of another resource left nearby, hold partly full when its node runs dry: it should head for the other node with an empty hold, not go home. Read from the executable, not run on the bench.

## Follow-ups

- [ ] Roots, a loaded freighter whose node runs dry with no node left to pick: Roots' replacement mining step docks at the freighter's remembered station when that station is still valid, and otherwise stops with the load aboard; STA64 sends the cargo home to the nearest station that takes it (read from the executable, static; not measured) (#1731).
