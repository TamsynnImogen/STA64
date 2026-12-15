# Target hardpoint keys follow each game (#1950, part of #883)

## Needs your check

- [?] Bench (#1772), stock Armada II: a fixed-geometry duel with many shots, the shooter beside one system's aim nodes: that system's share of hits rises by about the facing weight's share.
- [?] Bench (#1772): a hit whose location was rolled at fire on a system that dies before the hit lands; STA64 sends it to the hull (INTERIM).
- [?] Static: With the facing blend on: drop the pre-blend rescale; after the blend, split each out-of-action system's whole blended weight evenly over the hull, the working systems and the crew (when the unit has crew), then split a crewless unit's crew weight evenly over the hull and the working systems; with no other sharer the hull takes it. Also establish whether a timed switch-off counts as out of action here. (fix: The redistribution runs only with the facing blend on, after the blend, on the blended weights (the percentages are not rescaled first). Each system that is out of action gives its whole blended weight in equal parts to the hull, every working system and the crew (when the unit has crew), and drops to zero; then, on a unit with no crew, the crew's blended weight is split the same way over the hull and the working systems. With one sharer only (the hull), the weight goes to the hull. Without the blend nothing is redistributed; read from the executable, static)

## Follow-ups

- [x] The facing blend uses the first node of a weapon's hardpoint list as its firing node; the original picks the list's node nearest the target per shot (same gap as the multi-node `weaponHardpoints#` item). Done in #1975; the range and arc pre-filter is a line of `odf-hit-location-followups.md`.
- [x] `extraWeaponHardpoints`: only the first name is used; the Fleet Operations hooks pass the whole list (dormant: shipped data names one node). Done in #1975 for the aim and the facing blend; the drawn muzzle is a line of `odf-hit-location-followups.md`.
- [ ] `extraWeaponHardpoints`: Fleet Operations 3 without the key is not measured (bench, #1772).
- [x] Projectiles fly to the target's centre in the simulation; the original flies them to the rolled location's node. Only the drawing aims at the node. Done in #1975.
- [ ] Other ordnance that rolls a location in the original (chain and plasma specials) still rolls at the hit, without a shooter's facing. Reflected beams and missiles roll on their new target since #1975.
- [x] Tests: a snapshot taken with an Armada II family shot and a beam in flight that carry a rolled location restores both and steps to the same digest; `restore_hit_locations` refuses an unknown shot id, a beam index past the list, a location past the hull and rows out of order.
- [x] The renderer matches a rolled location to its drawn shot by shooter, weapon, mount and target; two shots of one mount at one target in the same frame's batch both draw to the later location (drawing only). Done in #1975.
