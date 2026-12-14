# Cloak orders and script cloak calls follow the engines

## Follow-ups

- [ ] An engage cut short by an immediate cloak (the order's engage was under way) still plays the built-in non-stock look's completion bands; only an immediate cloak with no engage before it skips them.
- [ ] The cloak order's research gate skips non-player issuers (the bench, an eliminated seat's script orders); the engine's ability check runs for every engage. Extend it if a mission is found to rely on that.
- [ ] First Roots tutorial, headless: in the section whose hook cloaks the enemy craft, two script orders are reported: `giveOrder GreenAlert` is unsupported, and the later attack order on the player's station reports no target entity (the craft attacks the station later on its own).
- [ ] Fleet Operations XML tech trees: STA64 treats a cloaking device the tree does not list as never researched in every profile, as the engines' text-tree look-up does (read from the executables, static). Whether the Fleet Operations hook's XML tree answers the same for an unlisted item is not read; the FO 4 (Evolution) XML trees leave out a station cloaking device whose stations they list, so those stations cannot cloak in `fleetops4` until this is settled.
