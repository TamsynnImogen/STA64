# Mission searches and counts for mods (#2028, B7a)

## Follow-ups

- [ ] Armada II `GetInputControlPointer`: no host fills `A2.inputControls` yet, so every control reads 0; the client needs to publish its current control values by name (local client only: it must not feed the deterministic sim). The `key` field's meaning is not established.
- [ ] `FindGameEvent` (both games): an event whose name repeats in the events file keeps the first one's number, and later ids count unique names; the original counts every block, including ones that fail to parse.
- [?] Armada I team strength: the 200-step recompute is taken as 20 s, as in Armada II; Armada I's AI step length is not read.
- [ ] `GetNearestRepairFacility` (both games): whether a starbase whose ODF sets `repairFacility` is on the original's yard list is not established; STA64 searches shipyards and build yards only.
- [ ] `GetNearestVehicle` (both games): a vehicle is a ship here (stations left out), inferred from the call's name and its type test; not checked against a station that moves.
- [ ] Out-of-range team numbers in the new searches raise (STA64's rule); the original reads past its tables (undefined).
