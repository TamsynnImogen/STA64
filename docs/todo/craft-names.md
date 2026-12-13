# Ship names drawn by the simulation (#1767)

## Needs your check

- [?] Craft names (#1767): in stock Armada II, Fleet Operations 3.x, 4.0 and Roots, build several craft of one class: no two share a name while the class has an unused one; after the list is used up the repeat shows `-A`, then `-B`. A hero keeps a name another craft of its class carries. Bench (#1772).

## Follow-ups

- [ ] Craft names (#1767): the blank rows of `possibleCraftNames` are no names here (the draw is over the non-blank rows, companion keys keep the source row); how the original handles a blank entry in the list is not measured.
- [ ] Craft names (#1767): the draw happens at the end of the tick that created the craft, in id order, a unit under construction included; the original draws in the craft's constructor. The same order of draws, a different place in the tick.
- [ ] Craft names (#1767): a craft made by a replacement (weapon swap, rank promotion) draws a new name; the original's class change draws anew too, but a carry-over of the old name in the replacement chain was not traced.
- [ ] Craft names (#1767): a script's own name for a craft (which in the original frees the drawn name's counter and keeps the script's text) is held separately as the script-set name; it does not release the drawn name's counter here.
- [ ] Craft names (#1767): the Armada I routine has the same shape but was not traced in detail (suffix letter rule, hero test).
- [ ] Craft names (#1767): a snapshot from before format 121 loads its craft without names (the type caption shows); the original saves the name index with the craft.
- [ ] Craft names (#1767): a replay recorded under the legacy-queue or legacy-scouting formats still replays under those old format numbers, with the name draw of this build.
