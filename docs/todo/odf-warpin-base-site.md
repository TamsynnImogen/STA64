# warpIn: a computer side's results fly to its base site (PR #2555)

## Needs your check

- [?] Fleet Operations, Roots: in a skirmish, a computer player's warp-in reinforcements arrive at its base, not beside the hidden object that called them.

## Follow-ups

- [ ] Where a computer player founds its bases (Armada II family, `sta_ai` `skirmish`): the original founds a starbase's base beside the nearest planet without one (the planet's radius plus `cfgPLANET_BASE_BUILD_BUFFER` out, at a random angle) and a mining station's at the best resource, and builds there by the build list's `m_base_num`. STA64's planner stands every station around the seat's start and reads `m_base_num` only for the site `warpIn` flies to, so a new base is reported at its founding station's own place. When the planner learns to expand, `base_sites.rs` takes the original's sites and draws the angle from the planner's own stream.
- [ ] The original drops a base whose place has become unsafe (threat and losses there) at the side's next station order, and passes on to the next base when one has no room; STA64's planner has neither step, so its bases stay (`skirmish/base_sites.rs`; read from the executable, static).
- [ ] A construction ship working on a mining station near a base also counts as that base's mining station in the original; STA64 counts the place of the ordered station (`skirmish/base_sites.rs`; read from the executable, static).
- [ ] Review low: a trading station also counts as a mining station when the original founds a base (not when it asks whether a base has one), so an order for one founds a base that is not there yet; STA64 founds only for the `starbase` and `mining` classes (`skirmish/base_sites.rs`, `note_station_order`; read from the executable, static).
- [ ] Review low: the original lets a computer side's first few station orders pass without building or founding anything; STA64's planner orders, and so reports its first base, at once (`skirmish/base_sites.rs`; read from the executable, static).
- [ ] Review low: when a build list names the same station in several rows, STA64 takes the base number of the first row, as it takes that row's limit, so a later row's `m_base_num` is never used (`skirmish/mod.rs`, at the `note_station_order` call). The original goes by the row it works on.
