# Model parts under the damage node are always drawn (PR #2633)

## Needs your check

- [?] [FO4] A ship whose model keeps hull parts directly under `damage` is whole at full hull, in play, in a yard while it is built and in the selection's strategic icon.
- [?] [A2 FO4 Roots] A station whose class has no engine and no weapon hit points shows the parts under its `engines` and `target` nodes undamaged, as in the original.

## Follow-ups

- [ ] [A2 FO3 FO4 Roots] Crew steps: the original shows the parts inside `crew` one by one, depth first, as the crew share falls relative to the race's `crewYellowStatus` (read from the executable, static); STA64 draws none. Bench scene: an authored ship and station whose `crew` node has one child with eight marked meshes under it, full hull, all systems on; set the crew to full, then down in steps of a tenth to 0, one frame per step; note at which share each mesh appears, and whether refilling the crew hides it again. Also one mesh directly under `crew`.
- [ ] [FO3 FO4 Roots] System nodes not measured there: `shields`, `life` and `sensors` in Fleet Operations 4, those and `target` (weapons) on a ship in Roots, all in Fleet Operations 3; inferred from Armada II, where all five were. The bench tool cannot switch these systems off in the Fleet Operations builds yet. Bench: a ship with each system shot out or disabled in turn, one frame each; also a station without shield generator, life support or sensor hit points.
- [ ] [A1] The original was not run for these nodes. Same scene in Armada I: the system nodes, the `crew` node (STA64 shows it below half the hull points, its own number) and a class with systems without hit points (STA64 does not count them as off there).
- [ ] [A2 FO3 FO4 Roots] What a station without engine or weapon hit points shows of those two nodes while it is being built was not measured; STA64 hides them until it is finished (`absent_off` in `crates/sta_sim/src/appearance.rs`).
- [ ] [A2 FO3 FO4 Roots] A placement ghost and a holographic disguise leave out the `damage` group (read from the executable, static, for a model drawn on something other than a craft of its own class). Bench: place a station with a mesh directly under `damage`, and disguise a ship as such a class.
- [ ] [FO3] The rules for `damage`, the system nodes and `hardpoints` are inferred from the shared engine. Run the same authored ship and station once.
