# PR #1853: Respect legacy map classes

Evidence grade: static reader checks (#1793) and synthetic definitions. Original runtime comparison pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `dont_load_SOD` | Legacy profiles | A flag could suppress ordinary models. | Ignore the flag and follow the class. | No legacy reader. Native retains the switch. |
