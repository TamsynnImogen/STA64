---
"sta64": minor
---

In Armada II, Fleet Operations and Roots, utritium balls and other effect objects (`u_ball_obj`) now fire their `areacannon` and `areamissile` weapons by themselves, at everybody in range their `hitCondition` allows, until their `lifeTimer` ends. The stand-in damage around an ultritium burst (`damageValue`, `effectRadius`) is gone: the ball's own weapon does the damage. Rules that depend on a weapon's own class, such as the `hitCondition` table of an `areamissile`, now also apply when the weapon has an ordnance.
