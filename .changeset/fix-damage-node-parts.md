---
"sta64": patch
---

Ships and stations no longer miss hull parts: whatever a model keeps directly under its `damage` node is now always drawn, as in Armada II, Fleet Operations and Roots, instead of only once the hull was low. In those games a class without hit points for a system, such as `enginesHitPoints = 0`, now shows the parts under that system's node all the time, the `crew` node no longer appears at half hull, and in every game nothing under `hardpoints` is drawn.
