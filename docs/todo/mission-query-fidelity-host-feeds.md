# Mission queries and host feeds: batches C7 and C8 of #2028 (#2048)

## Follow-ups

- [ ] `SetSpecialEnergy` (Armada II): the original stores the value unclamped (above the maximum, below 0) and recomputes its ratio; the sim's `Edit::SetEnergy` clamps to 0..maximum.
- [ ] Resource writes: a header without a `MAX_*` key leaves the original's compiled maximum, which STA64 does not carry (1e9 stands in). The unlimited-resources team flag waits for a third starting-resources choice in the lobby.
- [ ] `GetAttackLocation` with two objects at the same point: the original divides by zero (NaN); STA64 still raises and counts it.
- [ ] `FindGameEvent`: the original starts a block at any line holding `{` and keeps the name's leading spaces; a block that fails to parse still takes a number. STA64's events parser numbers the blocks it closes. The client's own event playback still keeps one event per name.
- [ ] `GetInputControlPointer` reads 0 and `MonitorInputControls` never calls back (deliberate: per-client input stays out of lockstep mission Lua). A later deterministic path could carry player input as recorded commands, so the same values reach every peer and every replay; the original's `key` field meaning is not established.
- [ ] Impulse calls' `alive_craft` (`orders.rs`) and `derelict::fixture` still take STA64's kind for the engine's craft bit; move them to `queries::engine_craft` with tests (continues the `live_craft` item of `mission-query-fidelity.md`).
- [ ] Roots `Player.maxOfficers` still floors at 0 and caps at 1e9 in the sim (`economy/personnel.rs`); the original stores the value unclamped (a sim change).
- [ ] `IsShipAliveAndOffMap` and `GetMainEnemyBaseLocation` raise for a host that passes no map bounds; the campaign host always passes them (tested).
- [ ] Out-of-range team numbers keep raising in the resource writes and searches (undefined in the original).
