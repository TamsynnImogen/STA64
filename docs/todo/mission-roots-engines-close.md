# Roots engine systems: zero-hit-point systems and the invincible flag (part of #2028)

- [x] The per-object invincible flag is read only by the damage routine and the health setter (decreases); a black hole's kill, self-destruct, boarding, crew loss, timed crew/shield/energy drains and the life-support drain ignore it, as STA64 does; `CraftCannotDie` keeps its own rules (read from the executable, static). Tests added in `sta_sim`. (#2028)
- [x] The original's life-support drain looks only at whether the system is online, so a class with no life-support hit points loses crew from the start when `lifeSupportLoss` is positive, as in STA64 (read from the executable, static). Test: `a_class_with_no_life_support_hit_points_drains_crew_from_the_start`. (#2028)
