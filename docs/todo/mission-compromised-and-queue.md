# Mission queries: compromised units and queue checks (mission/compromised-and-queue)

## Needs your check

- [?] `InQueue` (#2028 M8): bench (#1772) a ship ordered to repair in stock Armada II: STA64 now answers true once it is in the yard's line within the waiting reach, false on the way there (read from the executable, static: the engine adds it when it reaches the queue's entry point). Check when the original's answer turns true.
- [?] `IsCompromised` / `GetRealTeam` during a computer override (#2028 M8, #539): STA64 now answers the pre-takeover team (read from the executable, static). Bench a mission rule on an overridden hero ship.

## Follow-ups

- [ ] `InQueue` (#2028 M8), Armada I and II: the yard-launch line of a newly built craft, the new-freighter line of a mining station, the decommission line and the tech-assimilator line set the queue stage in the original; the sim places new craft and drives them out with no queue state. Add a launch state if a mission or mod depends on it.
- [ ] `IsCompromised` / `GetRealTeam` (#2028 M8): a script `SetRealTeam` or a permanent capture (boarding, assimilation) during a temporary takeover changes the engine's team field but the true team stays the stored pre-takeover team until the takeover ends; STA64 drops the takeover row once the controller no longer owns the unit and answers the new owner.
