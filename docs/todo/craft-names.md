# Ship names drawn by the simulation (#1767)

## Needs your check

- [?] Craft names (#1767): in stock Armada II, Fleet Operations 3.x, 4.0 and Roots, build several craft of one class: no two share a name while the class has an unused one; after the list is used up the repeat shows `-A`, then `-B`. A hero keeps a name another craft of its class carries. Bench (#1772).

## Follow-ups

- [ ] Craft names (#1767): a craft that drew a blank row of `possibleCraftNames` shows its type caption here; what the original's HUD shows for an empty name (and for an empty name with a repeat suffix) is not measured.
- [x] Craft names (#1767): the draw happens at the end of the tick that created the craft, in id order, a unit under construction included; the original draws in the craft's constructor. The same order of draws, a different place in the tick. Review (#1904): ids follow creation order, so first-unused and suffix outcomes among craft of one tick match the engine; only a craft removed earlier in the same tick could free its name sooner than the engine's deletion would (not measured). (accepted: same draw order as engine only different tick place; reviewed)
- [ ] Craft names (#1767): a craft made by a replacement (weapon swap, rank promotion) draws a new name and keeps it. In stock Armada II the routines that swap one craft for another (separation, cloning, evolving) draw in the new craft's constructor and then hand it the old craft's name: a name that matches an entry of the new class (case-insensitive) takes that row with a suffix by its count, any other text (a suffixed name) is kept as written and frees the drawn row (read from the executable, static). The Fleet Operations hook binds the same name setter, but its replacement path was not traced.
- [ ] Craft names (#1767): a script's own name for a craft is held separately as the script-set name and does not touch the drawn name's counter here. In the original the script's name goes through the same setter: text matching an entry of the class takes that row (and its counter, with a suffix), any other text frees the drawn row (read from the executable, static).
- [ ] Craft names (#1767): the Armada I routine has the same shape but was not traced in detail (suffix letter rule, hero test).
- [x] Craft names (#1767): a snapshot from before format 121 loads its craft without names (the type caption shows); the original saves the name index with the craft. (accepted: old snapshots load without names; pre-alpha no compatibility)
- [x] Craft names (#1767): a replay recorded under the legacy-queue or legacy-scouting formats still replays under those old format numbers, with the name draw of this build. (accepted: old-format replays keep playing under old numbers; pre-alpha)
