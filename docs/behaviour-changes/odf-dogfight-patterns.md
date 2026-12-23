# PR #2514: Dogfight patterns follow each game

Evidence grade for every row: read from the executable, static (the pattern routines of stock
Armada II, byte for byte the same in the Fleet Operations 3.x and 4.0 engines and in Roots; no hook
patches them). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| fly-by pattern | A2, FO 3.x, FO 4.0, Roots | STA64's own steering: a pass at a share of the weapon range, at the target's height, no memory between updates | the engine's run: from an anchor (where the run started) past the target on a randomly drawn side at the smaller of the longest weapon range and twice both bounding radii, on past it by a share of the longest regular range; near the end of a run the next starts from there on the other side; kept per craft for its attack, saved and in the digest | the engine's fly-by routine |
| circle pattern | A2, FO 3.x, FO 4.0, Roots | an orbit at a share of the weapon range with a fixed lead, at the target's height | an orbit at `cfgDOGFIGHT_RADIUS_MODIFIER` times the target's bounding radius, at most the longest weapon range (specials included), with a minimum for a craft with a point-aimed regular weapon; the aim `ANCHOR_PURSUIT_POINT_ANGLE` ahead on the circle, at the lower of the craft's height and the height at weapon range | the engine's circle routine |
| cloverleaf pattern | FO 3.x, FO 4.0, Roots | STA64's own lobe steering (the engine geometry under stock Armada II only) | the engine geometry, as under stock Armada II; `cfgCLOVERLEAF_RADIUS_MODIFIER` is read under these profiles too | the same engine routine in every Armada II engine |
| pattern aim points | A2, FO 3.x, FO 4.0, Roots | fly-by and circle aims could lie off the map | kept on the map | every pattern routine keeps its aim on the map |
