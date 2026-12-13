# PR #1916: Restore pre-cloak snapshot and journal digest verification

| key / rule | profiles | before (STA64) | after | why |
| --- | --- | --- | --- | --- |
| Older snapshots and supported pre-repeat replays with special energy | All | Two empty cloak tables could change the digest | Verify with the recorded layout and keep the current digest for new games | Snapshot 122 introduced both tables after those records were written |
