# Controllers use their weapon without research

- [ ] Armada I: whether its salvage controller asks the tech tree for the tractor is not read; STA64 asks (`ferengi.rs`, the search of `step_ferengi` outside the Armada II family).
- [ ] Armada II family: a commanded special asks no research where it fires (read from the executables, static). STA64 still asks for two: a `missileDetonator` on a craft without the missile controller (`orders/missile_detonator.rs`; no shipped craft is one, read from data) and a freighter's converted Mine attack (`step_ship_attacks`; no shipped craft sets `weaponForShips`, read from data).
