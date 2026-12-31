# Computer player strategic map, Armada II family (PR #2456)

## Follow-ups

- [x] Nothing reads the strategic map yet: the goals part (#2050, strategic planner part 3) multiplies the cell sums by the plan's priorities (`intrinsic_value_bonus` among them). Done in the goals part (`skirmish/goals.rs`); `intrinsicValue` stays partial until the fleets give orders from the goals (follow-up in docs/todo/ai-goals.md).
- [x] The engines keep the station counts, their distances, the resource count and the distance to explored ground in one copy each team's pass rewrites; STA64 keeps one per seat. A reader in the same team's pass sees the same either way; whether the goals' matching steps read another team's copy in the engines is for the goals part to check. Checked: they do (follow-up in docs/todo/ai-goals.md).
- [x] Exploration failures are stored and readable, but nothing counts them yet: the explore goals and fleets (#2050, parts 3 and 4) report a craft that gets no path.
- [ ] A small cell width from a mod can build grids up to STA64's cell limit per layer, held for each computer seat and written into every save, and the goal grid (several goals per cell) grows with it; a tighter limit, or one sized by the map, would keep memory and saves bounded (review of #2456).
