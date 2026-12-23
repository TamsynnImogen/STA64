# PR #2525: AI temporal weapon location score

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `AItargetLocation` on a temporal (stasis) weapon | Sta2Classic, Fo3, FleetOps4, Fo4 | never cast by the computer | cast at the enemies' mean position while the caster is under fire, a shielded enemy is picked and the enemies' summed `attackPower` is above the minimum | the original's first location branch for the effect |
