# ODF: missile detonator craft per game (#2310)

## Needs your check

- [?] #1772 `missileDetonator` ram against a ship: whether a craft under the missile controller with a very short-range detonator reaches its firing gap when the target's shield push holds it off (STA64 keeps the craft-to-craft push, and the ram presses into it every tick).
- [?] #1772 `missileDetonator` far move under the missile controller: whether its move toward a far craft target warps. The controller asks for warp only toward a far planet; STA64 lets the long leg to a craft warp as its attack approach does.
- [?] Roots ram craft in a match: ordered to attack an enemy ship, it flies into the ship, opens its black hole there and is gone; it does not stop short of the target.

## Follow-ups

- [ ] #2309 adds a beneficial-target pick at the top of the attack steering: a missile-controller craft (`orders::missile_detonator::missile_controller`) must skip it, as its ram consults no target choice. Whichever of the two PRs merges second adds the guard.
