# HUD: damaged-ship cycle per profile

## Needs your check

- [x] Roots: does the damaged-ship key take only craft on screen, and does it take own non-producer stations? The routine's loop shows no screen or station test (static); STA64 still keeps ships on screen (interim). Bench (#1772). Read (executable, static): it takes every own non-producer, non-miner object, stations included, whose origin projects into the view; built in `odf-ainame-roots-small.md`'s PR.
- [?] Roots: the key binding for the select-next-ship action is W for Roots and FO 4 in STA64; confirm the binding for FO 4 (it runs the stock cycle now).
- [?] Roots: `UnitDef::is_producer_class` is a class-name list reused from the yard rule, not the engine's producer flag itself; check the list (mining, research, planet) and the miner test (`mines()`, which includes the freighter class) against the executable (static). Partly checked in `odf-ainame-roots-small.md`'s PR: the trading station is a producer too (added for this key); the planet entry and the miner test are not read.
- [?] Roots: the shield test sums the four facings against the summed maximum; the routine reads one shield value. Check how the single value relates to the facings.
- [x] `roots_damaged`: a unit whose hull maximum is 0 counts as damaged (0 <= 0). Guard it if such a unit can reach the view. (done: such a unit is never damaged in STA64, behaviour-change row in `docs/behaviour-changes/odf-drive-at-object.md`) Read since: the original counts it as damaged (no hull maximum counts as no hull left), and STA64 does again (`odf-ainame-roots-small.md`'s PR).
