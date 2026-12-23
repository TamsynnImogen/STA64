# AI: temporal weapon location score, first branch (PR #2525)

## Needs your check

- [?] Armada II family: a computer ship with a temporal (stasis) weapon that sets `AItargetLocation` now casts it at the enemies' mean position while it is under fire and the enemies' summed `attackPower` is above the minimum. Confirm on the bench that a computer ship in Roots uses its stasis weapon that way (#1772).

## Follow-ups

- [ ] Temporal location score, interim: the original's crew test reads the class's crew (no class crew: a full fraction); STA64 reads the unit's own maximum crew. The two differ only for a unit whose crew was set apart from its class.
- [ ] A temporal weapon aimed at points without `AItargetLocation`: the original scores it against the unit candidates (its score ignores the unit) and casts it at the picked unit; STA64 does not cast it. No data combines the two.
- [ ] Temporal location score: the reach gate measures the nearest enemy surface to surface, but the stasis cast at a point (`specials/a1.rs`, `in_range`) needs the point within `range` of the caster's centre. When the enemies' mean position lies beyond that (a spread group, or one enemy near the edge of reach with large radii), the computer picks the cast, the order is refused, and the team's special turn is spent with nothing cast. What the original does with a point beyond `range` (fires anyway, approaches, or drops the shot) is not read; until then, skip the score when the point is out of cast range, or let the order approach.
