# PR #2473: ODF: transferStats carries timed effects and Roots colony state to the replacement

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `transferStats`: timed effects on the source (shared sight, drains, speed boost, chant, invulnerability, boarding party, spy, repair, stasis hold) | Fo3, FleetOps4, Fo4 | Only the slow and the timed system disables were copied; the other effects ended with the source | Each is copied onto the new object unscaled with the time it had left (hooks, static) | The hooks copy the source's timed effects to the replacement |
| `transferStats`: planet colony state | Fo4 | A planet replaced by a planet started with no population | The population is copied when both objects are planets (hook, static) | Roots copies the colony block between planets |
