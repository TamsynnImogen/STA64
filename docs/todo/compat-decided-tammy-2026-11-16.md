# Backward compatibility gaps (Armada I, Armada II, Fleet Operations): Decided (Tammy, 2026-11-16)

- [ ] `docs/data/odf_classes.md`, `techtree.md`, `cfg.md` and `aip.md` still carry per-game file counts, sample values and stock file names from the old `tools/data_inventory.py` run; reduce them to names and presence flags as `odf_keys` now is (ADR 0003), then drop the `--reports` warning.
- [ ] ODF key grades in `docs/data/odf_support.csv` come from code review; the `parsed` rows (read, nothing uses them) and the keys `sta_content::coverage::READ_ODF_KEYS` lists as read but the review found unused (about 40) need a decision: apply, or take them off the list.
- [ ] ODF key lookup is reproduced per profile. `[A1]`: a key matches the first
  line in file order whose start equals the key (case-insensitive) and which
  contains `=`; there is no word boundary, so an earlier `keyX = ...` line
  shadows `key`, and a file's own lines come before its includes. `[A2]` and
  `[FO]`: the whole key must match, case-insensitive. `sta_odf` is exact for
  every profile today; prefix lookup belongs under `Profile::Sta1Classic` only.
  Still to read for `[A2]`: which of two duplicate keys wins. Fixtures: `keyX`
  before `key`, own line against included line, a line without `=`.
- [ ] `[A2]` Armada II saved games must be readable. No reader and no WORKPLAN
  row yet (Armada I saved state is CON-40). First step: an inspection tool that
  walks a save and reports every record, before any import into the sim.
