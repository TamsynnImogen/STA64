---
"sta64": patch
---

Roots shows you the map's resource moons at the start of a match, and computer players may plan around them at once, as the mod intends: a cannon that searches its own targets with `hitMode` 1 to 6 now finds craft whose class is `hidden` or `ignoredAsTarget`, and a map's resource marker places the hidden craft its `replaceweapon` makes beside the moon. An effect object (`u_ball_obj`) with a `replaceweapon` that acts by itself (`replacementInstant*`) now builds its replacements, such as the ships Roots calls in. The computer player counts ground under its stations and helper pods as explored too.
