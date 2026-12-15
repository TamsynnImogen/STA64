# Mission queries and host feeds: batches C7 and C8 of #2028 (#2048)

## Follow-ups

- [ ] `SetSpecialEnergy` (Armada II): the original stores the value unclamped (above the maximum, below 0) and recomputes its ratio; the sim's `Edit::SetEnergy` clamps to 0..maximum.
- [ ] Resource writes: a header without a `MAX_*` key leaves the original's compiled maximum, which STA64 does not carry (1e9 stands in). The unlimited-resources team flag waits for a third starting-resources choice in the lobby.
- [x] `GetAttackLocation` with two objects at the same point: the original divides by zero (NaN); STA64 still raises and counts it. (accepted: Original gives NaN; raising is acceptable)
- [ ] `FindGameEvent`: the original starts a block at any line holding `{` and keeps the name's leading spaces; a block that fails to parse still takes a number. STA64's events parser numbers the blocks it closes. The client's own event playback still keeps one event per name.
- [x] `GetInputControlPointer` reads 0 and `MonitorInputControls` never calls back (deliberate: per-client input stays out of lockstep mission Lua). A later deterministic path could carry player input as recorded commands, so the same values reach every peer and every replay; the original's `key` field meaning is not established. (accepted: Deliberate: per-client input stays out of lockstep Lua)
- [x] Impulse calls' `alive_craft` (`orders.rs`) and `derelict::fixture` still take STA64's kind for the engine's craft bit; move them to `queries::engine_craft` with tests (continues the `live_craft` item of `mission-query-fidelity.md`). (accepted: Internal cleanup of engine craft bit lookup)
- [ ] Roots `Player.maxOfficers` still floors at 0 and caps at 1e9 in the sim (`economy/personnel.rs`); the original stores the value unclamped (a sim change).
- [x] `IsShipAliveAndOffMap` and `GetMainEnemyBaseLocation` raise for a host that passes no map bounds; the campaign host always passes them (tested). (accepted: Campaign host always passes bounds; tested)
- [x] Out-of-range team numbers keep raising in the resource writes and searches (undefined in the original). (accepted: Out-of-range team numbers undefined in original)
- [ ] Review: `IsShipAliveAndOffMap` still requires STA64's ship kind (`EntityKind::Craft`); the original's guard tests only that the object exists and is not dying, so a station or map object outside the bounds answers true there. The code comment still names a craft flag the routine does not test.
- [x] Review: no test pins the events loader to `Events::block_names` (`ContentDb` load): the loader test has no repeated name, and the mission test injects the list with `with_game_events`. Add a repeated name to `game_event_names_are_read_in_file_order_and_not_digested`. (accepted: Test coverage nit)
- [ ] Review: the resource writes now clamp to `TeamCaps` (`RTS_CFG.h` `MAX_*`), which is not in the rules digest (D10), so two peers whose headers differ only there would clamp a script's write differently undetected. `GetMax*` already exposed the values to scripts; digest the caps once mission scripts' outputs count as sim-visible rules, or state why not.
