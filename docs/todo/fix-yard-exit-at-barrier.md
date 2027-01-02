# Ships leave a yard that stands beside a map barrier

## Needs your check

- [?] Roots: build a shipyard close beside an invisible map barrier, with its exit towards it. New and repaired ships come out and fly to their rally point, and damaged ships get in.

## Follow-ups

- [ ] A ship whose engines are off on its guided way out of a yard stays on that way until they are back, also where a field shuts it (`step_repair_departures` in `sta_sim` `repair/service.rs`).
- [ ] Where a field covers the start of the guided way into a repair berth or freight dock, the start moves beside that field, but may land in a second one or be put back by the map edge. The ship then gives up after about a minute (`entry_beside` in `sta_sim` `regions.rs`).
- [ ] The start of a guided way in that lies under another station is not moved (same place).
