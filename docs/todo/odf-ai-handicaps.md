# Computer players: build-time and cost handicaps (PR #2481)

## Needs your check

- [?] STA64's plain skirmish computer counts as the medium level and the easy and hard presets as their levels, as the mission API's seat kinds already do. Which level a new computer seat starts at in each profile's set-up is a separate question (#2421).

## Follow-ups

- [x] Match options for the AI build-time slider, the AI resource-cost slider and the unit (global) cost modifier, with each profile's range (#2421): carried in `GameOptions`, the lobby, the protocol, saves and replays, then multiplied into `ai_handicap::rows_of` and the cost factor (the unit cost modifier applies to human seats too, on build and destroyed costs). Until then each counts as one, the original's default. Done in the setup sliders PR (`docs/todo/odf-setup-sliders.md`).
- [x] Fleet Operations hooks: the recycle payouts take the same cost factor. Done in the scaled-costs PR (`docs/todo/economy-scaled-costs.md`): the explicit amounts not truncated, the fractions of the truncated build cost in Fleet Operations 4 and Roots.
- [ ] Fleet Operations hooks: rank-up payouts and the hook weapon use costs take the same cost factor, not truncated; STA64 scales neither yet.
- [x] Stock Armada II recycle refund: the engine pays the recycle fractions of the team's cost getters, so a computer seat's refund is a share of its handicapped, truncated cost (read from the executable, static); STA64 still refunds from the unscaled cost (`Sim::recycle_cost` in `crates/sta_sim/src/economy/recycle.rs` should take `Economy::build_cost`, with a test). Done in the PR for the `Part of #1993` follow-ups.
- [ ] Fleet Operations 4 and Roots read a build cost as an unsigned number, so a negative cost scaled by a factor other than one comes out as a meaningless amount for a computer seat; STA64 scales it like a positive one (interim; behaviour-change row).
- [x] The skirmish AI planner (`sta_ai`) reads unscaled build costs when it decides what it can afford and what it holds back, so a computer seat with a cost handicap below one waits for more than it pays, and one above one queues items its yard then waits on. The original's AI reads its resource needs through the team's handicapped cost getters (read from the executable, static); the AI should read the seat's `Economy::build_cost`. Done in the same PR.
- [ ] Armada I: a computer team's build time takes Armada I's own difficulty factor (its combined cost-and-speed entries, two harder levels); not implemented, Armada I keeps the unscaled time.
- [ ] The skirmish AI's resource priority sums of its build plan (`resource_plan` in `crates/sta_ai/src/skirmish/mod.rs`) still read unscaled costs; the original reads them through the handicapped getters too (read from the executable, static).
