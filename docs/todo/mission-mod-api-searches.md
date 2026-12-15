# Mission searches and counts for mods (#2028, B7a)

## Follow-ups

- [x] Armada II `GetInputControlPointer`: no host fills `A2.inputControls` yet, so every control reads 0; the client needs to publish its current control values by name (local client only: it must not feed the deterministic sim). The `key` field's meaning is not established. Done in #2028 C7/C8 (`mission/query-fidelity-host-feeds`). Reads 0 by rule: per-client input stays out of lockstep mission Lua (follow-up in `mission-query-fidelity-host-feeds.md`).
- [x] `FindGameEvent` (both games): an event whose name repeats in the events file keeps the first one's number, and later ids count unique names; the original counts every block, including ones that fail to parse. Done in #2028 C7/C8 (`mission/query-fidelity-host-feeds`). Every block numbered, a repeat too.
- [?] Armada I team strength (bench): measure the time between two strength recomputes in a running match to get Armada I's mission update length. (settled: Armada I recomputes team strength once every fixed number of mission updates (one per sim step); read from the executable, static)
- [x] `GetNearestRepairFacility` (both games): whether a starbase whose ODF sets `repairFacility` is on the original's yard list is not established; STA64 searches shipyards and build yards only. Done in #2028 C7/C8 (`mission/query-fidelity-host-feeds`). Starbases are on the Armada II list (read, static).
- [x] `GetNearestVehicle` (both games): a vehicle is a ship here (stations left out), inferred from the call's name and its type test; not checked against a station that moves. Done in #2028 C7/C8 (`mission/query-fidelity-host-feeds`). Armada II: any Craft (read, static); Armada I keeps ships.
- [x] Out-of-range team numbers in the new searches raise (STA64's rule); the original reads past its tables (undefined). (accepted: Out-of-range team numbers undefined in original)
