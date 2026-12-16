# PR #2136: Economy keys from the per-game sweep follow each game (Roots first)

Evidence grade for every row: read from the executable and the hooks, static. No row was measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `trickleAmount`, `trickleMiningRateFraction` | Sta2Classic, Fo3, FleetOps4, Fo4 | trickle on planet nodes only, with both keys and a positive floor | every node kind with a floor trickles (zero is a floor); an absent fraction is the engine's fixed absolute yield | the engine's node routine has no kind test and no hook touches it (#1786) |
| node below its floor | Sta2Classic, Fo3, FleetOps4, Fo4 | an authored amount below the floor depleted to it first | the node is set to the floor at once and trickles | the engine's order of tests (#1786) |
| `isInfinite` node at or below its floor | Sta2Classic, Fo3, FleetOps4, Fo4 | full rate, never the trickle | the trickle branch, as for any node | as above |
| absent node `miningRate`, orbital `miningMultiplier` | Fo3, FleetOps4, Fo4 | unset: an orbital station earned nothing | the engine's built-in defaults, as in stock Armada II | no hook reads or patches the keys (#1786) |
| orbital station resource | Sta2Classic, Fo3, FleetOps4, Fo4 | the node's own resource, banked as that resource | the first resource in engine order the station handles and the node holds above zero, banked as metal; none, no income (a node at a floor of zero pays no station) | the engine's orbital branch credits metal whatever it drains (#1786) |
| destroyed-unit cost timing | Fo3, FleetOps4, Fo4 | charged at the end of the tick from the live unit (a same-tick script removal lost it) | charged in the step the dying phase starts | the hooks charge in the destroy step (#1731) |
| destroyed-unit cost on team elimination | Fo3, FleetOps4, Fo4 | an objective-mode elimination charged every removed unit | nothing is charged | elimination never reaches the destroy routine (#1731) |
| race without `normalCrew` / `lotsCrew` (mod races, and one playable stock Armada II race omits both) | Sta2Classic, Fo3, FleetOps4, Fo4 | no team crew pool at all: no crew, no accrual (and the Armada I header fallback could apply) | the team starts at zero crew and accrues as usual; no header fallback | an absent race start key is zero in skirmish (#1731) |
| `crewCost` with a fraction | Sta2Classic, Fo3, FleetOps4, Fo4 | kept fractional | the fraction is dropped | the Armada II family engines read it as a whole number |
| Roots `percentNebulaWarn` sentinel | Fo4 | no effect beyond the nebula warning | the class is an officer-cap carrier: its `maxExtraWeapons` raises the builder's team's raw officer limit on a finished build and lowers its owner's on destruction | the Roots engine's build and destroy routines |
