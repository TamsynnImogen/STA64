# Build and repair keys from sweep slice R2

Open lines are tracked in #1969.

- [ ] [AI] The skirmish AI's site search still treats every nebula as its bounding square; it should call the shared `site::region_obstacle` so its sites match the sim's nebula rule (#916).
- [ ] [A2 FO Roots] The HUD's object-footprint overlay still draws a nebula's bounding square, not the grid square it blocks under the Armada II family.
- [ ] [FO] Latinum nebula classes are not map regions; whether they block building (`canWeBuildInHere`, `addToPathPlanner`) is not tested.
- [ ] [FO3] The 3.x replacement admission has no tech test; STA64 still applies a tree's tech test where a Fo3 tech tree exists. Mode 1's reversed tech test under 3.x is not traced.
- [ ] [FO4 Roots] Replacement admission is also skipped when the owner's AI team is active with its AI flag cleared; not implemented.
- [ ] [FO] `invincible` (class flag copied to the object: no health decrease, no damage allocation, still targetable): not read.
- [ ] [FO] `originalClass`: the double-click "all of this type on screen" rule that matches by the clicked craft's `originalClass`; STA64 matches by def only.
- [ ] [FO] `transferExtraWeapons` (default 1): extra-weapon statuses are not carried to the replacement.
- [ ] [FO] `replacementEnemyOfAll`: the "enemy of all unlike" relation is not modelled.
- [ ] [FO] `replacementEvent`: read, but no voice line is played on the new (or old) craft.
- [ ] [FO] `priorityBuild`: the item is not inserted after the active build.
- [ ] [FO] `beneficialBuild`, `beneficialBuildForce`, `beneficialBuildRadius`, `beneficialBuildInvert`, `footprintAligned`: not read (also #1951).
- [ ] [FO3 Roots] `isResearchedByYard`: the AI's yard routing of research pods exists for FleetOps4 only.
- [ ] [FO] `replacementAnimate`: the new unit's model animation is not triggered.
- [ ] [FO] `replacementFindOpenSpot`: STA64's own ring search, not the engine's open-spot routine.
- [ ] [A2 FO Roots] `alwaysRecomputeRallyPoint`: STA64 recomputes the default rally point at every launch (as if always set) and clamps at the map edge where the engine negates the axis; matters for moving or turning yards only.
- [ ] [FO] `replacementDontRemoveFootprint`: matters once replacements interact with the station grid (a replaced station's grid block).
- [?] [FO] `repairsShields`: shields a repair ship restores per second against a yard (#1772).
- [x] [all] Review of #1968: bump the replay `FORMAT_VERSION` at the rebase (one past main's), with its paragraph and the refused-formats test. The Fo3 cloak refusal, the replacement admission and the nebula placement rule change a match's outcome while no golden digest moves.
- [ ] [Native] Review of #1968: the loader reads `canWeBuildInHere` under Native (it enters the content digest) but `site::region_obstacle` keeps STA64's bounding-square rule there, so the key has no effect; either honour it under Native or leave it unread there.
