# PR #1879: Cloaking looks, sounds and voices as in each game; Roots cloak switches

Evidence grade: read from the executables, static (stock Armada I and II; the Fleet Operations hooks'
stock devices follow stock Armada II; Roots as patched), unless the row says otherwise. Replay format 35.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| cloak voice | all | none | the local player's craft says `eventCloakEngage` when an engage is accepted and `eventCloakDisengage` when a disengage starts | the engines say it at the state change |
| cloak sound | all | none | the device's `fireSound` at the engage, `offSound` at the disengage start | same |
| alert on engage | Sta2Classic, Fo3, FleetOps4, stock devices only | unchanged | a human player's craft at green goes to yellow (which engine level is green: inferred) | the stock engage branch; Roots patches it out, Armada I and `cloakingdeviceimp` have none |
| `stepSize` zero | Fo4, stock devices | ignored | a ship a yard finishes engages its cloak at once (normal engage); script and map spawns not covered | the Roots constructor tail |
| hull opacity, stock look | Sta2Classic, Fo3, FleetOps4, Fo4 | fixed 2.5 s ramp to 0.1, bands and green front | linear over `effectTimer` between full and 0.2 (Fo4 0.6), no bands | engine constants and ramp |
| hull opacity, stock look | Sta1Classic | as above | one global opacity shared by every craft in transition, ping-pong by 0.005 per device call (counting only devices in transition: inferred), 0.2 cloaked | the shared material |
| Refit look | all | unchanged | unchanged | kept |
