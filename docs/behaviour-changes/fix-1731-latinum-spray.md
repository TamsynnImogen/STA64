# PR #1885: Attach the latinum spray to the freighter

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `latinum_spray_emitter`, `latinum_spray_hardpoint` | Sta2Classic, Fo3, FleetOps4, Fo4 | No cargo spray | Attach the emitter at the named node and advance the spray clock in proportion to the latinum load fraction | Keys and load fraction static, firing clock static in Armada II and derived in the hooks (#1731). |
