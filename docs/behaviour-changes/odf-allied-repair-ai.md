# PR #2417: Allied repair at AI-owned ally yards in Fleet Operations profiles

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `alliedRepairUpgrade` | Fo3, FleetOps4, Fo4 | An AI-owned ally yard admitted confirmed allies only after building its `alliedRepairUpgrade`. | An AI-owned ally yard whose class names an `alliedRepairUpgrade` admits confirmed allies before building it (both in the simulation and in the client's repair-yard check). Human-owned ally yards still require the upgrade; `Sta2Classic` still admits no ally yard. | Matches all three Fleet Operations hooks (read from the executable, static). |
