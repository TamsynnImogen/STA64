# Right clicks and shortage lines (hud/click-context)

- [ ] Armada I: which owner a right click asks for a disguised unit, and in which order a build button names what is short, are not read; both keep STA64's earlier rule (`context.rs`, `production/afford.rs`).
- [ ] A freighter whose `weaponIndexForShips` names a weapon still asks the real owner when it offers to mine a ship (`context::mines_ships`), in every Armada II family game, so its cursor can give a disguise away. Which owner the engine asks there is not read.
