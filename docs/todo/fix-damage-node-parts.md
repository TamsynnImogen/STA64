# Model parts under the damage node are always drawn (PR #2633)

## Needs your check

- [?] [FO4] A ship whose model keeps hull parts directly under `damage` is whole at full hull, in play, in a yard while it is built and in the selection's strategic icon.
- [?] [A2 FO4 Roots] A station whose class has no engine and no weapon hit points shows the parts under its `engines` and `target` nodes undamaged, as in the original.

## Follow-ups

- [ ] [FO3 FO4 Roots] System nodes not measured there: `shields`, `life` and `sensors` in Fleet Operations 4, those and `target` (weapons) on a ship in Roots, all in Fleet Operations 3; inferred from Armada II, where all five were. The bench tool cannot switch these systems off in the Fleet Operations builds yet. Bench: a ship with each system shot out or disabled in turn, one frame each; also a station without shield generator, life support or sensor hit points.
- [ ] [A1] A class with systems without hit points was not run in the original (STA64 does not count such a system as off there). The other nodes were: the crew parts, `lights` and the system nodes of a derelict.
- [ ] [A2 FO3 FO4 Roots] What a station without engine or weapon hit points shows of those two nodes while it is being built was not measured; STA64 hides them until it is finished (`absent_off` in `crates/sta_sim/src/appearance.rs`).
- [ ] [A2 FO3 FO4 Roots] A placement ghost and a holographic disguise leave out the `damage` group (read from the executable, static, for a model drawn on something other than a craft of its own class). Bench: place a station with a mesh directly under `damage`, and disguise a ship as such a class.
- [ ] [FO3] The rules for `damage`, the system nodes and `hardpoints` are inferred from the shared engine. Run the same authored ship and station once.
