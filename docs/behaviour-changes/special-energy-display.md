# PR #1718: info bar special energy text follows FO's display mode

Evidence grade for every row: read from the executable and the Fleet
Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `specialEnergyDisplayMode` = 1 | Fo3, FleetOps4, Fo4 | info bar special energy shown as a percentage | `now / max`, rounded half to even | the FO hooks' info-bar text rule |
| `specialEnergyDisplayMode` = 2 | Fo3, FleetOps4, Fo4 | percentage | ready text / empty text / seconds until full | the FO hooks' info-bar text rule |
