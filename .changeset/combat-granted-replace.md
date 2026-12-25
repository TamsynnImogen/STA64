---
"sta64": patch
---

Fleet Operations and Roots: a `replaceweapon` that a ship is given by `extraWeapon` now starts by itself when it sets `replacementInstantPlayer`, `replacementInstantAI` or `replacementInstantDerelict`. Its delay counts from the hit, so it must be shorter than `extraWeaponTime`.
