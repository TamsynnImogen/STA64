# PR #2326: Simulation: spawn configured neutral wreckage on eligible losses

Evidence grade: read from A2FOWreckage and checked in synthetic content, simulation and a three-layer testbed. Original-engine frequency and eligibility still need comparison.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| wreckage | A2, FO3, FleetOps4, Roots, Native | destruction removed the unit | eligible explosions can leave a neutral class at the last position and heading | mods author debris as a replacement ODF |
| wreckageChance | same profiles | ignored | use 0 through 100 percent, default 100, disable invalid rules | deterministic loss rolls with no extra combat draws |
