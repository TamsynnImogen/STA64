# Guards and rams by the class radius (fix/guard-ram-class-radius)

- [?] Fleet Operations and Roots: a ram strikes at its weapon's `range`, a little before the hulls touch, and the rammer is gone in the same moment; compare how it looks with the original.
- [ ] A ram that is ready runs at its target as a special effect of its own (`Status::Ramming`), while the hooks give it the common rule of a targeted special (closes in, then fires). Drop the separate run and let the special order do both.
- [ ] A ram whose target is in reach but outside the fire arc, and nearer than the ship can turn to (`tooCloseToTurn`, or inside its turning circle), comes to rest and stands there with the run still on until the target moves or a new order comes. Whether the original stands too is not read.
- [ ] A special ordered at a target that is already in reach but outside the fire arc is refused (`specials/a2/order.rs`); the original keeps the order and tries again every update (read from the executable, static). Applies to every targeted special of the Armada II family.
