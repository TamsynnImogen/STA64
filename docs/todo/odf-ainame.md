# aiName chooses the behaviour controller (PR #2402)

## Needs your check

- [?] Roots, stock Armada II, Fleet Operations 3.x and 4: units and stations of the install still take orders as before (every one names a controller the game knows); a mod unit with a missing or misspelt `aiName` now refuses every order (#2400).

## Follow-ups

- [x] A craft or station without a controller still fires and picks targets on its own; in the original the idle routine belongs to the controller (#2400). Done for the Armada II family in PR #2476; Armada I is in `odf-ai-name.md`.
- [x] Select-all-visible should skip objects without a controller; click and box selection keep them (#2400). The list is the next-ship cycle's; done in PR #2476.
- [x] Station idle rules by controller rather than class label: the starbase controller differs from the craft controller only in its idle target choice; compare the two routines statically first (#2400). Done in PR #2476.
- [x] Hidden helper objects of class `pod` that name a controller run it in the original, some with weapons; STA64 keeps them as inert props (#2400). Their automatic specials run in `odf-ainame-controllers.md`'s PR.
- [ ] The trader controller on classes other than the cargo ship, and build or rally orders to a producer without a controller: not traced (#2400). The salvage controller on another class is traced and built for the Armada II family (`odf-ainame-scavenger-tow.md`'s PR).
- [x] Command palette state for an object without a controller: not traced; STA64 still offers the unit's buttons and only refuses the order (#2400). Traced: the buttons stay enabled, as in STA64; the lit states are followed up in `odf-ainame-controllers.md`.
- [x] Setting-type orders (attack mode, autonomy, alert, cloak, decommission, recrew, crew transport) are refused with the rest for an object without a controller; whether the original routes each of them through the controller or sets it on the object directly is not traced (#2400). Traced: every one goes through the controller; only a mission script's cloak, recrew and decommission calls write the object, and STA64 now takes the script cloak.
- [x] The original stores an order on an object without a controller; STA64 drops it, so a mission script's command queries (current command, attack or stop mode) on such a unit read idle, where the original may report the stored order. Not traced (#2400). Traced: the stored order is never reported; the queries answer no mode, now in STA64 too (`GetCurrentCommand` too, since `odf-ainame-roots-batch-2.md`'s PR).
