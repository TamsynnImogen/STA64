---
"sta64": minor
---

Area weapons (`areacannon`, `areamissile`) in Armada II, Fleet Operations and Roots now choose their targets as the originals do. Unless `hitCondition` says otherwise they hit everyone in range, your own and allied ships and stations included, whatever the weapon's target keys say: set `hitCondition = 2` to spare your side. One that asks for a target searches around its own ship instead of hitting the clicked one, energy is spent even when nobody is in range, and in Fleet Operations and Roots `hitCondition` values from 3 up and `validTargets` now count.
