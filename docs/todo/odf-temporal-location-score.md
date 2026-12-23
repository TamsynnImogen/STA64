# AI: temporal weapon location score, first branch (PR #2525)

## Needs your check

- [?] Armada II family: a computer ship with a temporal (stasis) weapon that sets `AItargetLocation` now casts it at the enemies' mean position while it is under fire and the enemies' summed `attackPower` is above the minimum. Confirm on the bench that a computer ship in Roots uses its stasis weapon that way (#1772).

## Follow-ups

- [ ] Temporal location score, interim: the original's crew test reads the class's crew (no class crew: a full fraction); STA64 reads the unit's own maximum crew. The two differ only for a unit whose crew was set apart from its class.
- [ ] A temporal weapon aimed at points without `AItargetLocation`: the original scores it against the unit candidates (its score ignores the unit) and casts it at the picked unit; STA64 does not cast it. No data combines the two.
- [ ] Temporal location score, interim: the reach gate measures the nearest enemy surface to surface, but the stasis cast at a point (`specials/a1.rs`, `in_range`) needs the point within `range` of the caster's centre. STA64 now gives no score when the enemies' mean position lies beyond that (a spread group), so the team's special turn is not spent on a refused order (test `a_temporal_location_special_skips_a_mean_position_beyond_its_cast_range`). What the original does with a point beyond `range` (fires anyway, approaches, or drops the shot) is not read.
- [ ] Temporal location score: the shielded-enemy test takes the shared helper's most-shields pick (`Situation::enemy_candidates_where`), which picks an enemy even when every assessed enemy has zero shields; whether the original's most-shields slot stays empty for shieldless enemies is not read (review of #2525).
- [ ] The same zero-shield most-shields pick feeds the other computer special scores that read the shielded candidate; it predates #2525 and is not changed here (review of #2525).
