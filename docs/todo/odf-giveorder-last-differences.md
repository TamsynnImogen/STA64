# Mine orders: last three giveOrder differences closed (odf/giveorder-last-differences)

## Follow-ups

- [ ] A mission's Mine order aimed at a live object, given to a freighter whose class has a weapon for ships: the engine turns it into an attack order on that object whatever its owner or kind (read from the executables, static); STA64 attacks only an enemy craft or station and otherwise keeps the Mine order. What the engine's attack order then does with a friendly or non-craft target was not read.
- [ ] An empty freighter's node across a move or an attack: the engine keeps it (only a Mine without a target or a stop clears it, read from the executables, static); STA64's idle record keeps only the carried resource and drops the node.
- [ ] Node order after loading a saved game: the engine rebuilds its node list as the saved objects are created again (the save's object order was not read); STA64 keeps entity ids across a snapshot, so its order does not change.
