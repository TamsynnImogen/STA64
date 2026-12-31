# Attack patterns: ordered and from the buffer slots (fix/ship-buffer-patterns)

## Follow-ups

- [ ] Armada II family: a ship whose pattern is circle, cloverleaf or an ordered fly-by does not close in on a target out of reach first; it flies the pattern from where it is, at combat speed and without warp. A Roots slot's circle or cloverleaf does so from the second attack on, a slot's fly-by never (read from the executables, static). STA64 closes in as in any attack and starts the pattern in reach. It changes how fleets of the computer arrive: a second reading and a bench look first, and stuck counts before and after.
- [ ] Armada II family: a computer's ship at the hard level whose first weapon has a positive `impulseToHitModifier` starts with the fly-by ordered, which wins over the Roots slots (read from the executable, static; whether the weapons exist yet when the engine asks is not read). STA64 has no such rule.
- [ ] Roots: a ship with a regular `targetLocation` weapon stands and shoots in an attack instead of taking its slot's pattern (read from the executable, static). STA64 flies the pattern. No known content has such a ship.
- [ ] Fleet Operations fighters: Roots' hook sets the cloverleaf once, when the fighter starts, so an order or a formation can clear it (read from the hook, static). STA64 sets it again every update while the fighter has a carrier and removes any pattern while it has none (`fleet_ops4.rs`, `step_fighters`).
