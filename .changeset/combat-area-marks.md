---
"sta64": patch
---

Fleet Operations and Roots: weapons that hit several targets at once (`cannonimp`) now leave alone units that are marked as no target, or that a mission has taken off limits, following `hitMode` and `hitInvalid` as in the original. In Roots, with a `hitMode` of 1 to 6, they also hit the ships that fire from their cloak, unless `hitCloaked = 2`.
