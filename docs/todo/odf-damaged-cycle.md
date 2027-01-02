# HUD: damaged-ship cycle per profile

## Needs your check

- [?] Roots: `UnitDef::is_producer_class` is a class-name list reused from the yard rule, not the engine's producer flag itself; check the list (mining, research, planet) and the miner test (`mines()`, which includes the freighter class) against the executable (static). Partly checked: the trading station is a producer too (added for this key); the planet entry and the miner test are not read.
- [?] Roots: the shield test sums the four facings against the summed maximum; the routine reads one shield value. Check how the single value relates to the facings.
