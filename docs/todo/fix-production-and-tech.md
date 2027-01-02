# Building, paying and the tech tree follow each game

## Needs your check

- [?] Armada II family: order a construction ship to build, stop it halfway. The unfinished station goes, and dilithium, metal and crew are back at what they were.
- [?] Roots: let a mission script, or the bench, order a ship the tech tree does not offer at a yard. Nothing is built. Does the computer voice say a line then, and which? The hooks call a routine at that point that was not followed (read from the hooks, static); STA64 drops the job in silence.
- [?] Fleet Operations 3.x: finish a stronger and then a weaker shield pod. The weaker one, finished last, sets the shields.

## Follow-ups

- [ ] Fleet Operations and Roots: the newest finished engine pod sets the team's engine value, whatever its level, as in stock Armada II (read from the hooks, static). STA64 keeps the highest level (`latest_pod_decides` in `crates/sta_sim/src/ship_upgrades.rs`).
- [ ] Armada I: whether stopping a construction ship gives the station's price back is not read; STA64 gives nothing back (`refund_stopped_site` in `crates/sta_sim/src/production/mod.rs`).
- [ ] Armada II family: a yard that is decommissioned or replaced by a script while it builds loses its paid job as a destroyed one does (`Sim::remove_entity`). What the original does with the job then is not read.
- [ ] Armada I: whether a destroyed yard's running job is refunded is not read; STA64 refunds it (`LostJobs` in `crates/sta_sim/src/production/rules.rs`).
- [ ] Roots: a station whose owner's race has `usesCrew = 0` should take new crew without drawing on the team's crew; the recrew step and its toggle in `crates/sta_sim/src/recrew.rs` still use the pool.
- [ ] Captured producers ask the tech tree for the owner's race. The tests for special and regular weapons still use the race of the class: `researched_in_world` in `crates/sta_sim/src/specials/a1.rs`, and the weapon requirements, weapon icons and range rings of the HUD. Read which race each game takes there.
- [ ] Fleet Operations 4 and Roots, dormant (no installed file sets `queueInstantDeduct`): such a producer accepts an item the tech tree does not list, tests only capacity when the job starts, and refunds a refused job (read from the hooks, static). Loosen the order test and the start test together, or an accepted job is lost at the head of the queue.
- [ ] Armada II family: a stop order from a script or a computer player leaves an ordinary yard's running job alone, and waiting jobs stay until the next build order. A construction ship or an evolving craft cancels its job with a refund, or drops its waiting job (read from the executable, static). STA64 drops the whole queue with a refund.
- [ ] Armada II family: a finished station takes the race its construction ship has at that moment, not the one it had at the start (read from the executable, static). STA64 keeps the race of the start (`team_pool.rs`, pinned in `rerace_tests.rs`). Shows only when a script changes the race meanwhile.
- [ ] Armada II: the team-wide effect of a ship-upgrade pod is set when the pod is built and removed when it goes, so after a capture the old owner keeps it (read from the executable, static). Under the Fleet Operations hooks this holds only for pods that go with the station. Compare the owner STA64 takes in `ship_upgrades.rs`.
- [ ] Armada II: two human players may give each other resources and units if neither treats the other as an enemy; each kind needs its setup option. The giver's stock limits the amount. Starbases and producers cannot be given. A resource the receiver's race does not use is converted at a loss where a rule exists, otherwise nothing is given (read from the executable, static). `gift_recipient` in `ownership.rs` refuses in stock Armada II.
- [ ] Fleet Operations: which buttons of the build-time setting are enabled for the host, a guest and a single player is not read (`crates/sta64/src/frontend/build_time.rs`); the ranges and steps are.
- [ ] `reserveItem#` and `secondaryBuildItem#` are marked partial without a reason on record; no difference was found in what was read. Compare `slot_accepts` in `production/research.rs` with the station's slot search and regrade both.
- [ ] Fleet Operations: when a pod stays with its old owner after a capture, STA64 frees its slot for the captor. What the original does with the slot is not read.
- [x] One test per profile that the build page leaves out an item the tech tree does not list. (done in fix-roots-tech-tree)
