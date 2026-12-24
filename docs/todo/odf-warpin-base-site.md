# warpIn: a computer side's results fly to its base site (PR #2555)

## Needs your check

- [?] Fleet Operations, Roots: in a skirmish, a computer player's warp-in reinforcements arrive at its base, not beside the hidden object that called them.

## Follow-ups

- [ ] Where a computer player founds its bases (Armada II family, `sta_ai` `skirmish`): the original founds a starbase's base beside the nearest planet without one (the planet's radius plus `cfgPLANET_BASE_BUILD_BUFFER` out, at a random angle) and a mining station's at the best resource, and builds there by the build list's `m_base_num`. STA64's planner stands every station around the seat's start and reads `m_base_num` only for the site `warpIn` flies to, so a new base is reported at its founding station's own place. When the planner learns to expand, `base_sites.rs` takes the original's sites and draws the angle from the planner's own stream.
- [ ] The original drops a base whose place has become unsafe (threat and losses there) at the side's next station order, and passes on to the next base when one has no room; STA64's planner has neither step, so its bases stay (`skirmish/base_sites.rs`; read from the executable, static).
- [ ] A construction ship working on a mining station near a base also counts as that base's mining station in the original; STA64 counts the place of the ordered station (`skirmish/base_sites.rs`; read from the executable, static).
