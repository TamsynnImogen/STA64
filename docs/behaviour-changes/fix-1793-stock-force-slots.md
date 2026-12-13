# PR #1896: [#1793] Respect the nine stock starting-force slots

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| standardUnits# and minimalUnits# | Sta1Classic and stock Sta2Classic | Every positive index contributed | Query slots 1 through 9 independently, retaining duplicate units and the profile lookup policy. Only the effective standard force enters the existing digest field. | Both stock race loaders use nine single-digit queries (static executable evidence, #1793). |
