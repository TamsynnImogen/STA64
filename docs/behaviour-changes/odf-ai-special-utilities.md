# PR #2502: AI special-weapon utilities per profile

Evidence grade: read from the executable, static (Roots self-cast remodulation effect: read from data).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| computer special choice, equal scores | Sta2Classic, Fo3, FleetOps4, Fo4 | the candidate with the lowest id won | the first candidate wins (threat, shielded, nearest; weakest, strongest ally) | the original keeps the first on a strict comparison |
| `targetAlliedCraft` in the computer special choice | Sta2Classic, Fo3, FleetOps4, Fo4 | allies or enemies by effect kind | allies with the key, enemies otherwise (none with `targetEnemyCraft = 0`) | the original picks by the weapon's flags |
| threat candidate of the special choice | Fo3, FleetOps4, Fo4 | `attackPower` over shields | the hooks' threat score (`attackPower` over hull plus shields) | the hooks patch the assessment |
| `AItargetLocation` on a unit-target weapon | Sta2Classic, Fo3, FleetOps4, Fo4 | cast at a unit | never cast by the computer | the original never casts it usefully; STA64 does not reproduce its missing-unit read or wasted slot |
| point weapon without `AItargetLocation` | Sta2Classic, Fo3, FleetOps4, Fo4 | never cast by the computer | cast at the unit it picks (growing field, repulsion wave) | the original scores its unit candidates |
| growing-field cannon location weight | Fo4 | stock weight | twice the stock weight | Roots engine change |
| Roots remodulation weakest-ally pick | Fo4 | any ally | not cloaked and with shields | Roots engine change |
| remodulation with `needTarget = 0` | Fo4 | remodulates units in reach, never chosen by the computer | remodulates its carrier; the computer casts it when the carrier is hit and at half shields | Roots engine change |
