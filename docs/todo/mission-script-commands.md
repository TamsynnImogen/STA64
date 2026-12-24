# Mission command calls follow each game (#2028 C2)

## Follow-ups

- [x] `Mine` with no target, `CommandAllShips(MINE)`, `giveOrder(Order.Mine)` (#2028 C2): the engine clears the freighter's node and leaves the choice to the freighter's own mining step; STA64 now sends the order without a node and the Armada II family's mining step picks as each game does (`sta_sim::economy::node_choice`; the open parts are in `docs/todo/odf-mine-node-choice.md`).
- [ ] YELLOW_ALERT and GREEN_ALERT as commands (#2028 C2): the engine also drops the craft's current target; the sim's Armada II alert order does not.
- [ ] Bind the commands `CommandAllShips` and `SetCommandWhatWho*` still raise on: target commands without a target, decommission, follow, transport, patrol without a path, cancel build, rally points, repair.
- [x] `giveOrder(Order.Go, nil)` (#2028 C2): `giveOrder(Order.Go, nil)`: keep counting the call (the original's object form dereferences no object) and record it as a deliberate change in the behaviour-changes file. (fix: A Lua nil second argument selects the object overload (nil converts to an empty object reference, no other two-argument form accepts it), and that overload then uses the missing object: the original fails there, it gives no order; read from the executable, static) (done in #2123: the call is counted and gives no order, test `go_without_a_target_gives_no_order_and_is_counted` in `crates/sta_mission/src/api/tests/seats_session.rs`; STA64 already counted it before, so there is no behaviour change to record)
- [ ] Bind `TeamKamikaze` and `TeamAttackAll`, found nowhere in the crates.
