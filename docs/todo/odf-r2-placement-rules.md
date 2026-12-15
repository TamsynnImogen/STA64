# Build and repair keys from sweep slice R2

Open lines are tracked in #1969.

- [ ] [A2 FO Roots] The HUD's object-footprint overlay still draws a nebula's bounding square, not the grid square it blocks under the Armada II family. (build-ready: Armada II, Fleet Operations 3.x, 4.0 and Roots: rule as stated)
- [ ] [FO] Latinum nebula classes are not map regions; whether they block building (`canWeBuildInHere`, `addToPathPlanner`) is not tested.
- [ ] Fo3: admit replacement slots without a tech test in every mode (no tech-tree check and no mode 1 reversal); keep only the fleet-cap, allied-race and owner-race tests and their `replacementIgnoreFleetCap` / `warpIn` bypass. (fix: The 3.x hook admits a replacement slot without any tech test, in every select mode: its admission checks only the fleet cap, the required allied race and the owner-race limit (unless `replacementIgnoreFleetCap` or `warpIn` skips them), so there is no reversed tech test for mode 1 either. STA64 still applies a tree's tech test under Fo3 without `warpIn`, and reverses it for mode 1; read from the executable, static)
- [ ] [FO4 Roots] Replacement admission is also skipped when the owner's AI team is active with its AI flag cleared; not implemented.
- [x] [FO] `invincible` (class flag copied to the object: no health decrease, no damage allocation, still targetable): not read.
- [x] [FO] `originalClass`: the double-click "all of this type on screen" rule that matches by the clicked craft's `originalClass`; STA64 matches by def only.
- [x] [FO] `transferExtraWeapons` (default 1): extra-weapon statuses are not carried to the replacement.
- [ ] [FO] `replacementEnemyOfAll`: the "enemy of all unlike" relation is not modelled.
- [ ] [FO] `replacementEvent`: read, but no voice line is played on the new (or old) craft.
- [x] [FO] `priorityBuild`: the item is not inserted after the active build.
- [ ] [FO] `beneficialBuild`, `beneficialBuildForce`, `beneficialBuildRadius`, `beneficialBuildInvert`, `footprintAligned`: not read (also #1951).
- [ ] [FO3 Roots] `isResearchedByYard`: the computer player's yard routing of research pods applies under every Fleet Operations hook (FO 3.x, FO 4, Roots), not FleetOps4 only: when a computer seat picks a producer for a research pod class, a pod with `isResearchedByYard` goes to its yard-type producers, any other pod to the non-yard ones. STA64: widen the `FleetOps4` gate in `crates/sta_sim/src/tech.rs` to `has_fo_hook()`; stock Armada II and Armada I have no such key (ignore). (build-ready: FO 3.x, FO 4, Roots (hook, static): the key is read into the hook's class record in all three builds and consumed by the same replaced desired-unit producer choice (research-pod classes only: flag set -> the yard producer list, else the other list). Stock A2, A1: key absent (ignore))
- [ ] [FO] `replacementAnimate`: the new unit's model animation is not triggered.
- [x] [FO] `replacementFindOpenSpot`: STA64's own ring search, not the engine's open-spot routine. (accepted: Own ring search is a deliberate substitute)
- [ ] [A2 FO Roots] `alwaysRecomputeRallyPoint`: STA64 recomputes the default rally point at every launch (as if always set); matters for moving or turning yards only. The map-edge rule (negate the axis, no clamp) is done.
- [x] [FO] `replacementDontRemoveFootprint`: matters once replacements interact with the station grid (a replaced station's grid block). (accepted: Matters only once replacements meet the station grid)
- [?] [FO] `repairsShields`: shields a repair ship restores per second against a yard (#1772).
- [x] [all] Review of #1968: bump the replay `FORMAT_VERSION` at the rebase (one past main's), with its paragraph and the refused-formats test. The Fo3 cloak refusal, the replacement admission and the nebula placement rule change a match's outcome while no golden digest moves.
- [ ] [Native] Review of #1968: the loader reads `canWeBuildInHere` under Native (it enters the content digest) but `site::region_obstacle` keeps STA64's bounding-square rule there, so the key has no effect; either honour it under Native or leave it unread there.
