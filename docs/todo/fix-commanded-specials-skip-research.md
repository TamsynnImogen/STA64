# Commanded specials fire without research

- [ ] Armada II family: a mission script's special order out of reach is dropped. The original gives it the same command as a player's order, so the craft closes in and fires on arrival (read from the executables, static). `Sim::a2_special_hold_valid` holds orders of players only.
- [ ] Fleet Operations 4: whether the special order of the Lua `Entity` interface asks the tech tree in the original is not read. STA64 sends it as the owner's order, which asks (`api/spawn.rs`, `OrderIntent::Special`).
- [ ] Armada I: whether a mission script's special order asks the tech tree is not read; STA64 asks.
