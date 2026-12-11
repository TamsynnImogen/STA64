# PR #1803: Fleet Operations hook rules in all three FO profiles: gifts, allied repair, build yards, fighters

Evidence grade for every row: read from the hooks, static (the 3.x, Evolution and Roots hook
libraries; each rule below is the same routine in all three unless the row says otherwise). No
bench run.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| resource gift keys of a race | Fo3 | read `allowGiveLatinum` and `allowGiveBiomatter` for the second and fourth slot; dilithium gifts on unless the race set 0 | reads `allowGiveTritan` and `allowGiveSupply` for those slots and ignores the Evolution spellings; dilithium gifts off unless the race sets `allowGiveDilithium = 1` | the 3.x hook loads its own spellings into the same slots, and its dilithium default is off |
| `destroyMeWithResearchStation` | Fo4 | ignored | read and applied as in FleetOps4 | the Roots hook stores it in the same field with the same consumers (it only reorders two reads); the earlier "swapped storage" reading was wrong |
| `alliedRepairUpgrade` | Fo3, Fo4 | allies never repaired at your yard; the upgrade could be built again | once a yard has built its upgrade, confirmed allies may repair there and the yard cannot build it again (the build button hides) | every hook marks the yard when the upgrade finishes and checks the mark when choosing a repair yard, when building and for the build buttons; only the Evolution and Roots hooks also mark it on the radar, which STA64 does not draw in any game |
| single-use build yard (`buildyard` class, `moduleConf`) | Fo3, Fo4 | the yard stayed after launching; no module menu | the yard removes itself after a launch; `moduleConf` gives its module menu | the BuildYard class is the same code in every hook |
| fighter carrier tether (`supplyClasses`, `operationRange`) | Fo3, Fo4 | fighters had no carrier | a fighter picks a carrier, stays within its operation range and is decommissioned after a while without one | the carrier scan and the operation-range return are the same in every hook (Roots re-issues the return order every check; STA64 already does) |
| cease-fire edit | Fo3, Fo4 | refused | accepted; weapons without `overrideCeaseFire` hold fire during it | every hook patches the same cease-fire checks |
| victory re-check after a lost unit or a zero-hull edit | Fo3, Fo4 | every lost unit re-checked the owner | only units that count for victory (no change to the result) | `IamGameToTheDeathCondition` is read in every hook |
| HUD communications menu (gifts, vessel log) | Fo3, Fo4 | did not open | opens | the sim already accepted gifts and logged replacements in every FO profile |
| craft `ShieldHit` / `ShieldHitCritical` | Fo3 | the default shield-hit model | the craft's own model by shield level, as in Fo4 and FleetOps4 (the default model stays per game) | the 3.x hook reads both keys |
| replay format | every profile | format 28 recordings replayed | format 29; format 28 and older are refused | the rules above change Fo3 and Fo4 play where the content digest may not move |
