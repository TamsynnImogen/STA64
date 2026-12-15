# Station bounds

## Needs your check

- [?] Place a stock yard next to a map edge and route ships along its long and short sides. Compare clearance and the effect of disabling planner registration.
- [ ] Fleet Operations placement rules: require, with `beneficialBuildForce`, an own-team object of the `beneficialBuild` class within `beneficialBuildRadius` of the site (Fo3, FleetOps4, Roots; `beneficialBuildInvert` in FleetOps4 and Roots), and snap the site to the placement grid's cell centres with `footprintAligned` (FleetOps4, Roots). (fix: Settled: the vertical margins and the starbase planner exception act only on deep-space maps (a setup option STA64 does not have, and the Fleet Operations and Roots setups hide by default), so STA64's flat placement matches; the Roots defaults (`southBuffer`, `downBuffer`) are known and the placement one is applied. Still missing are the two hook placement rules: the `beneficialBuild` requirement (3.x, 4.0, Roots) and the `footprintAligned` grid snap (4.0, Roots); read from the executable, static)
