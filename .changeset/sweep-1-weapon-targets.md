---
"sta64": minor
---

Fleet Operations and Roots: `validTargets` now works on every weapon. A weapon fires only at the classes its table allows, so support and drain weapons skip the craft they are meant to skip; an order at such a craft is still taken, but no shot follows. In Roots the ordnance defence weapon runs by its own rules with its `shotDelay` and shoots hostile artillery rounds down in flight, no longer torpedoes its table does not list, and a special's `regularWeaponDelay` also holds point defence. A `unibeam` now does its damage when the beam ends.
