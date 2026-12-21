# aiName chooses the behaviour controller (PR #2402)

## Needs your check

- [?] Roots, stock Armada II, Fleet Operations 3.x and 4: units and stations of the install still take orders as before (every one names a controller the game knows); a mod unit with a missing or misspelt `aiName` now refuses every order (#2400).

## Follow-ups

- [ ] A craft or station without a controller still fires and picks targets on its own; in the original the idle routine belongs to the controller (#2400).
- [ ] Select-all-visible should skip objects without a controller; click and box selection keep them (#2400).
- [ ] Station idle rules by controller rather than class label: the starbase controller differs from the craft controller only in its idle target choice; compare the two routines statically first (#2400).
- [ ] Hidden helper objects of class `pod` that name a controller run it in the original, some with weapons; STA64 keeps them as inert props (#2400).
- [ ] The trader and salvage controllers on classes other than the cargo ship and scavenger, and build or rally orders to a producer without a controller: not traced (#2400).
