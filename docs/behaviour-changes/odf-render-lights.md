# PR #NNNN: Lights follow each game

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Nebula light (`one_in_n_chance_of_light_source`, `RTS_CFG.h` `ST3D_SHOW_LIGHT_SOURCE_INFO`) | Sta1Classic | Every nebula lit the hulls around it (the Armada II rule) | A nebula has its light only while the switch is above 0 (absent: on) and its draw against the chance comes out 0; the stock config turns the switch off, so stock Armada I nebulae light nothing | Armada I's nebula reads both (read from the executable, static) |
