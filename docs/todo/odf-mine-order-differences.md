# Mine orders: freighter node and drop-off differences (odf/mine-order-differences)

## Needs your check

- [?] Bench (#1772), stock Armada II: a half-loaded human freighter told (right-click) to unload at its only station, the station then destroyed on the way: it should turn back to a node with its load. Read from the executable, not run on the bench.
- [?] Bench (#1772), stock Armada II (and Fleet Operations 3.x): a human team's freighter with a part load, no station of its team that takes the load and no node left: does its Mine order end, or does it stay ordered and resume when a station is built? Not determined statically; STA64 keeps it heading home and waiting.

## Follow-ups

- [ ] Skirmish AI (`sta_ai`) still names its nodes, with its own per-resource balancing and per-node cap; the original computer player orders Mine without a node. Waits on the computer player's resource priority (odf-mine-node-choice), which needs a lockstep source: without it the freighters' own pick could starve the AI of a resource.
- [ ] A computer player's freighter drops its node when it reaches the station and picks again from there once empty (read from the executables, static). STA64 keeps the node, as the skirmish AI's named node would otherwise last one trip only; waits on the line above.
- [ ] A computer player's freighter and the engine's stop handler: besides an explicit stop, the handler runs where the mining step ends; it orders Mine without a node only past a repair-first check and flag branches that were not read in full. STA64 applies its "keeps looking" rule only where the mining step finds no node.
- [ ] Stock, Fleet Operations 3.x and Evolution, a human team's loaded freighter with no station that takes its load and no node: the engine's mining step falls to its per-update idle routine without changing the command; whether that ends the order is not determined (static read incomplete; bench line on #1772). STA64 keeps it heading home and waits with the load. STA64 is inconsistent here: a loaded human freighter keeps re-checking every update, an empty one ends its work.
- [ ] Empty freighter's carried resource for the right-click test (from odf-remembered-dropoff-station): the engine keeps the last resource it carried; STA64 counts the class's first hold once the job record is gone (interim; needs the record to outlive every end of the work).
- [ ] A mission script's Mine order on a live object that is neither node, transfer station nor an enemy craft the freighter can attack: STA64 mines on without a node in the Armada II family (inferred); the engine's order on such a target was not read further. A player's order there stays refused.
