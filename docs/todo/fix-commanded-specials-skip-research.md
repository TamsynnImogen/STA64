# Commanded specials fire without research

- [ ] Fleet Operations 4: whether the special order of the Lua `Entity` interface asks the tech tree in the original is not read. STA64 sends it as the owner's order, which asks (`api/spawn.rs`, `OrderIntent::Special`).
- [ ] Armada I: whether a mission script's special order asks the tech tree is not read; STA64 asks.
- [ ] Armada II family: a terrain artillery special that a mission script orders at a unit fires in reach at a unit its owner does not see, but an order held on the way waits until the owner sees it (`cast_a2_special` asks sight of a player's cast only). Read in the original which of the two holds for a commanded shot.
- [ ] Armada II family: what a mission script's special order without a target leaves of the craft's earlier order is not read. STA64 treats it as a player's press: a special still closing in is dropped and an attack without a target may stay (`Sim::drop_waiting_special`).
