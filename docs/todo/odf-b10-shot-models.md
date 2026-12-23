# Commando team in flight and micro drain life (PR #2517)

## Needs your check

- [?] Commando team in flight (#1772): in stock Armada II (Stock look), fire a commando team at a moving ship and confirm the team's model flies at unit scale from the carrier to the ship, its front along its flight, with no bolt, and then stays and falls on the ship as before.

## Follow-ups

- [ ] Commando team seek turn (#2333): the original turns the team with the missile's seek phase (its front turning at `omegaTurn` while `seekTime` runs) before it points at its step toward the target; STA64's sim flies the team flat at its target from launch, so the drawing has no seek turn either (INTERIM).
- [ ] Commando team in Armada I (#2333): Armada I still draws the plain bolt in flight; its drawing of the class was not read.
- [ ] Micro drain without `lifeSpan` and a target that is gone or turned invalid (#2333): the sim drops the shot with no hit, and the drawing ends with a target that is gone or dying (INTERIM); a target the shot may no longer affect (stasis, a changed relation) leaves the drawing flying on until the match ends. What the original's shot does then was not read.
- [ ] Micro drain on the frame before its first update (#2333): whether the original draws a shot that expires at once for one frame at the muzzle is not known (frame against sim order); STA64 draws nothing.
- [x] Micro drain with no tick of life fired after the special-shot update (#2333, review): `order_a2_special` pushes the shot with `expires` equal to the clock; a cast that runs after `step_a2_specials` in the tick (automatic casting, missile detonators) leaves it in the list when the clock moves on, and the snapshot check `expires >= tick` (`Specials::valid`) then refuses the save. Push no shot when its life is zero (the `Fired` event stays), and add a save round trip of that case. Fixed: `order_a2_special` holds no shot whose life is zero (the `Fired` event, energy and reload stay); `a_zero_life_micro_drain_cast_automatically_leaves_a_snapshot_that_loads` round-trips the case.
- [ ] Micro drain flight in the sim (#2333, review): the engine flies the shot straight from launch and a shot that misses flies on; STA64's sim steps it at the target each tick, so without `lifeSpan` it chases a slower target until it hits, while the drawing flies straight and ends only at that hit (INTERIM, older than this PR; the unbounded life makes it visible).
