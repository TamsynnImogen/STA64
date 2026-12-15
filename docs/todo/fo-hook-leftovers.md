# Follow-ups from the Fleet Operations hook rules in all three FO profiles

- [ ] Allied repair at an AI ally's yard (every FO profile): the hooks admit an ally's AI-owned yard whose class names an `alliedRepairUpgrade` even before it is built; STA64 needs the upgrade built. The client check needs the AI seats in the view.
- [ ] Gift ratios (`giveToOtherRace…Ratio`, with the 3.x hook's `Tritan` / `Supply` spellings): read by every hook, not read by STA64 in any profile.
- [ ] Gifts in stock Armada II: the transfer screen is the stock engine's, so Sta2Classic may give too (the hooks only add the per-race keys). Not compared; STA64 allows gifts under the FO profiles only.
- [ ] Repair-yard queue weight under Fo3, FleetOps4 and Fo4: the hooks' yard choice weighs the repair queue less than stock Armada II's; STA64 uses the stock weight everywhere.
- [x] AI yard-research rule (`tech.rs`, `isResearchedByYard`): stays FleetOps4-only until the AI claim (#916) compares it per hook; the key is read in every hook. (accepted: Research rule stays FleetOps4-only pending AI claim #916)
- [ ] Shield-impact tint and size per hook (`stock_shield_hits.rs`): the 3.x hook draws hits white at a fixed scale; Evolution and Roots follow their config entries. Not split per profile yet.
- [ ] `preferredSelect`: STA64 reads it in the selection code only; check the per-hook rule now that the Roots storage question is settled.
- [ ] Fighters joining their carrier's attack: every hook orders a fighter onto its carrier's attack target; the Roots hook drops one check before that order and clears the remembered target when the carrier is idle. STA64 models the carrier choice, the range return and the decommission only, in every FO profile.
- [ ] [?] Bench (#1772): a Dominion War race file with `allowGiveDilithium` absent offers no dilithium gift; an ally repairs at a 3.x yard after its upgrade is built.
