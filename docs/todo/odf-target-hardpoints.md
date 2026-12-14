# Target hardpoint keys follow each game (#1950, part of #883)

## Needs your check

- [?] Bench (#1772), stock Armada II: a fixed-geometry duel with many shots, the shooter beside one system's aim nodes: that system's share of hits rises by about the facing weight's share.
- [?] Bench (#1772): a hit whose location was rolled at fire on a system that dies before the hit lands; STA64 sends it to the hull (INTERIM).

## Follow-ups

- [ ] The facing blend uses the first node of a weapon's hardpoint list as its firing node; the original picks the list's node nearest the target per shot (same gap as the multi-node `weaponHardpoints#` item).
- [ ] `extraWeaponHardpoints`: only the first name is used; the Fleet Operations hooks pass the whole list (dormant: shipped data names one node). Fleet Operations 3 without the key is not measured.
- [ ] Projectiles fly to the target's centre in the simulation; the original flies them to the rolled location's node. Only the drawing aims at the node.
- [ ] Other ordnance that rolls a location in the original (chain and plasma specials, reflected beams and missiles) still rolls at the hit, without a shooter's facing.
