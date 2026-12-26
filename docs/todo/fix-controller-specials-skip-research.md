# Controllers use their weapon without research

- [ ] Armada I: whether its salvage controller asks the tech tree for the tractor is not read; STA64 asks (`ferengi.rs`, the search of `step_ferengi` outside the Armada II family).
- [ ] Armada II family: `missileDetonator` on a craft without the missile controller becomes a commanded special order, which asks no research in the original either (read from the executables, static). STA64 still asks when that weapon fires (`orders/missile_detonator.rs`). No shipped craft is one; mods only.
