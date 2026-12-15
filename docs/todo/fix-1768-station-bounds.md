# Station bounds

## Needs your check

- [?] Place a stock yard next to a map edge and route ships along its long and short sides. Compare clearance and the effect of disabling planner registration.
- [ ] Fleet Operations placement rules: require, with `beneficialBuildForce`, an own-team object of the `beneficialBuild` class within `beneficialBuildRadius` of the site (Fo3, FleetOps4, Roots; `beneficialBuildInvert` turns it into a must-not-be-near rule in FleetOps4 and Roots), and snap the site to the centre of its placement-grid cell with `footprintAligned` (FleetOps4, Roots). The vertical margins and the starbase planner exception act only on deep-space maps, so STA64's flat placement matches. Stock Armada II and Armada I: none of these keys. (build-ready: FO 3.x: beneficialBuild requirement (hook, static). FO 4, Roots: beneficialBuild requirement with beneficialBuildInvert, footprintAligned cell-centre snap (hook, static). A2, A1: no reader (executable, static))
