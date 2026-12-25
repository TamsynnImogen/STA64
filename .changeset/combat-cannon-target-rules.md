---
"sta64": patch
---

Fleet Operations and Roots: weapons that hit several targets at once (`cannonimp`) now take the nearest units first unless `autoTargetClosest = 0`. With a `hitMode` of 1 to 6 they also hit units their side does not see or a nebula hides, and in Fleet Operations 3.x and 4.0 `hitCloaked` counts ships that are still cloaking or decloaking.
