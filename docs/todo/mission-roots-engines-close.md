# Roots engine systems: zero-hit-point systems and the invincible flag (part of #2028)

- [ ] Whether the per-object invincible flag also stops what is no damage routine (a black hole's pull, a gravity well's kill, a mine's or special's own checks) was not read; STA64 applies it to damage and hull decreases only. `CraftCannotDie` keeps its earlier rules there. Read from the executable, static (damage path only). (#2028)
- [ ] A class that gives life support no hit points now starts with it offline, and STA64 drains its crew as for any life support that is down (when `lifeSupportLoss` is positive). Whether the original's crew drain runs for a system that was never online was not read; it needs a static reading of the life-support drain. (#2028)
