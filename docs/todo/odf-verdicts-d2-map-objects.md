# Later: Follow-ups from the map-object key verdicts (docs/odf-verdicts-d2-map-objects, 2026-12-14)

- [x] Armada I reads keys it does not have (must-stop, dormant: no Armada I data sets them): `craft_max_speed_fraction`, `addToPathPlanner`, `maxCrewGain`, `recyclesInPlace`, `reserveItem#`, `secondaryBuildItem#`. Gated off in the Armada I profile in #2075 (read from the executable, static).
- [ ] `maxCrewGain`: the Armada II family keeps a fixed built-in default per station class; STA64 defaults every station to none.
- [ ] `targetEnemyPlanets`: the original uses it for the automatic target pick only; STA64 also gates player orders and specials on it (read from the executable, static).
- [ ] `shipID` (quantum singularity): the original builds the craft at the spot and sends it through the new wormhole; STA64 spawns it neutral at the new gate's spot and does not send it through.
- [x] `damageThreshold`, `hullCrewModifier`: STA64 applies them to weapons only; a blast's hit carries hull damage without these crew rules, which the original's blast routine applies (read from the executable, static).
- [ ] `damageBase` of drones: STA64's drone damage was not compared with the original's rule (blast damage is read). (fix: Armada II drones: firing (with enough special energy) starts a timed damage effect on the target for `duration` whole seconds (a non-zero built-in default when absent). Each tick it deals `damageBase` plus half of `damageVariance`, both looked up for the target's kind like ordinary weapon damage, times ten per second, through the ordinary damage routine (shields, threshold and crew modifiers from the same lookups). `numDrones` only sets how many drone models fly; it does not scale damage. STA64 multiplies `damageBase` by `numDrones`, ignores the variance and factor ten and the per-kind lookup, and writes hull damage directly; it should follow the original rule; read from the executable, static)
- [ ] `closedScale`, `openScale`: STA64's Armada I defaults differ from the original's (read from the executable, static).
- [ ] `fieldRadius`: STA64's default for an absent key differs from the original's, which also differs per engine family (read from the executable, static).
- [ ] `pathing_cost`: STA64's default for an absent key comes from its nebula rule, not from the original's per-engine defaults (read from the executable, static).
- [ ] `numberOfWorkerBees`: absent, STA64 draws no bees; the original uses a built-in count (read from the executable, static).
- [ ] `workerBeeName`: legacy construction rigs now use the built-in model lookup when absent. Drone-type specials still need their own reader (static).
- [ ] `timeUntilTakeoff`, `timeUntilClosure`: STA64's defaults for an absent key differ from the original's (read from the executable, static).
- [ ] `weldingBeamSprite`, `weldingBeamWidth`: matching for rigs; drone-type specials read them in the original and STA64 does not (read from the executable, static).
- [ ] `orbitTime`: absent, STA64 uses no orbit time; the original has a built-in one (read from the executable, static).
- [ ] `dilithiumTransferRate`: STA64's Armada I default for an absent key differs from the original's (read from the executable, static).
- [x] Map-object blasts: trace whether a blast hit applies the `damageBase` variance and whether the drone rule matches the original; review of #1940 checked only what the re-audit states. (dup of odf-verdicts-d2-map-objects.md:8 drone damage rule check)
