# PR #2116: Armada I passive repair, planet crew bonus, recrew and regular weapon delay follow the bench

Evidence grade for every row: measured on the original Armada I (bench batch 5, #1772), unless the row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| passive system repair (`<system>RepairTime`, `repairStrength`, `repairYellow`, `repairRed`) | Sta1Classic | destroyed or damaged systems stayed so until a yard or repair ship mended them | every damaged system mends on its own, all at once; a destroyed one is back whole after its `RepairTime` x race `repairStrength` x crew-status factor, whatever its hit points | the original repairs passively (#1775); point-by-point pace and an absent key's one second a point are STA64's (interim) |
| a repaired system switches back on | Sta1Classic | at the first point a yard mended | once its last damage point is mended (yard, repair ship, nebula or passive repair) | a destroyed system comes back after the whole time in the original; the yard case is inferred from it |
| starbase crew near a planet (`planetCrewAccumulationModifier`, planet `crewModifier`) | Sta1Classic | the flat race rate | rate x race modifier x the nearest planet's `crewModifier` for a base built while the planet existed, any distance; planets added later change nothing | measured with planets added before and after the bases (#1785, #1553) |
| recrew post-hit hold | Sta1Classic | ten seconds without recrew after each hit | no pause | hits during a recrew did not slow it (#1765) |
| `regularWeaponDelay` | Sta1Classic | ignored | the craft's regular weapons wait this much longer after its special fires, as in the Armada II family | measured with the stock and a larger value (#2022, #1993) |
