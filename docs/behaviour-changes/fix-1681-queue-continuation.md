# PR #1893: Repeat deferred FO4 construction and preserve earlier journals

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Active missile reflector with zero reflection ratio | Roots and FleetOps4 deferred yards | Only the button changed | A successful completion adds a fresh unpaid job at the tail when the pre-completion queue had space. Switching off keeps existing jobs. | Static executable evidence and recovered production behaviour from #1691 (#1681) |
| Deferred admission | Roots and FleetOps4 | Waiting jobs did not recheck technology | Failed technology or capacity drops the head. Shortage waits, with one charge on start. | Static hook evidence (#1681) |
| Replay and save journals | All | New recordings used format 35 | New recordings use 36. Format 35 retains its prior queue rules with the same layout. Snapshot format stays 120. | Preserve recorded simulation results |
