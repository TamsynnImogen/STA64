# Model parts under the damage node are always drawn (PR #2633)

## Follow-ups

- [ ] [FO3 FO4 Roots] System nodes not measured there: `shields`, `life` and `sensors` in Fleet Operations 4, those and `target` (weapons) on a ship in Roots, all in Fleet Operations 3; inferred from Armada II, where all five were. The bench tool cannot switch these systems off in the Fleet Operations builds yet. Bench: a ship with each system shot out or disabled in turn, one frame each; also a station without shield generator, life support or sensor hit points.
- [ ] [A2 FO3 FO4 Roots] A placement ghost and a holographic disguise leave out the `damage` group (read from the executable, static, for a model drawn on something other than a craft of its own class). Bench: place a station with a mesh directly under `damage`, and disguise a ship as such a class.
