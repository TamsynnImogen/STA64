# Computer player strategic map, Armada II family (PR #2456)

## Follow-ups

- [ ] Nothing reads the strategic map yet: the goals part (#2050, strategic planner part 3) multiplies the cell sums by the plan's priorities (`intrinsic_value_bonus` among them), so `intrinsicValue` stays partial in the Armada II family until then.
- [ ] The engines keep the station counts, their distances, the resource count and the distance to explored ground in one copy each team's pass rewrites; STA64 keeps one per seat. A reader in the same team's pass sees the same either way; whether the goals' matching steps read another team's copy in the engines is for the goals part to check.
- [ ] Whether the engines' craft list holds planets (they would add threat, and the plan's never-effective planet bonus) was not established; STA64 counts craft and stations only.
- [ ] A loss of a neutral-owned unit changes no map: the engines decide by the neutral team's stance toward each team, which was not read (interim).
- [ ] A Fleet Operations per-class lifetime expiry logs a loss in the engines; STA64 removes such a unit without `Destroyed`, so no `Lost` and no log entry.
- [ ] Where the engines' AI step count starts against the game clock, and so which ticks a team's map pass falls on, was not measured (interim: step zero at clock zero, one step per tenth of a second).
- [ ] The engines answer a reader outside the grid from past the grid's end; STA64 answers the empty value. A settings entry below 1 gives STA64 no map, where the engines would build a broken grid.
- [ ] Not built: the station-weighted threat sum and power ratio (no reader found), the lowest-threat explored cell (only the craft flee point reads it), the largest known enemy base (one special weapon reads it), the distress-time layer (the existing campaign distress keeps its own), and the scouts' marking of their target cell; the parts that read them add them.
- [ ] Exploration failures are stored and readable, but nothing counts them yet: the explore goals and fleets (#2050, parts 3 and 4) report a craft that gets no path.
- [?] Which side a loss counts for: the engines ask the dead unit's team for its confirmed stance toward each team (the worse of both views); STA64 reads the observing seat's own view of the owner (`PlayerView::relations`, directional). They differ only where a mission sets a one-way relation. Which ally reading the map pass's threat and worth tests use was not recorded either (review of #2456).
- [?] The loss log hangs on `SimEvent::Lost`, which follows a `Destroyed` only. The engines log on every craft expiry except a Fleet Operations replace-vessel weapon's; STA64 removals without `Destroyed` (a decommission's end, a promotion or replacement that retires the old unit, the lifetime expiry above) log nothing. Which of those pass through the engines' expiry in each profile was not established (review of #2456).
- [ ] A small cell width from a mod can build grids up to STA64's cell limit per layer, held for each computer seat and written into every save; a tighter limit, or one sized by the map, would keep memory and saves bounded (review of #2456).
