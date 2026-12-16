# Mine orders: freighter node and drop-off differences (odf/mine-order-differences)

## Needs your check

- [?] Bench (#1772), stock Armada II: a computer player's freighter working a far node unloads at its station and then mines the node nearest that station. Read from the executable, not run on the bench.
- [?] Bench (#1772), stock Armada II: a half-loaded human freighter told (right-click) to unload at its only station, the station then destroyed on the way: it should turn back to a node with its load. Read from the executable, not run on the bench.

## Follow-ups

- [ ] A computer player's freighter given an explicit stop: the engine's stop handler orders it to mine again without a node (under conditions not read in full); STA64 applies the "keeps looking" rule only when its mining step ends with no node, not to an explicit stop order.
- [ ] Stock, Fleet Operations 3.x and Evolution, a human freighter with a load, no station that takes it and no node: the engine's step stops the order with the load aboard; STA64 keeps heading home and waits with the load (unloads if a station appears).
- [ ] Empty freighter's carried resource for the right-click test (from odf-remembered-dropoff-station): the engine keeps the last resource it carried; STA64 counts the class's first hold once the job record is gone (interim; needs the record to outlive every end of the work).
- [ ] `Mine(unit, h)` on a live object that is neither node, transfer station nor an enemy craft the freighter can attack: the engine's order on it was not read further; STA64 does nothing.
