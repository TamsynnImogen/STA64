# PR #2196: Nebulae run out by their lifeTimer and reach as far as their effectRadius says

Evidence grade: read from the executables, static (every game; the Fleet Operations engines and Roots run the same routines), unless the row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `lifeTimer` on a nebula class above 0 (map-placed or a script's nebula unit) | every profile | the nebula stayed for the whole game | it goes on the update after its timer (game time) drops below zero: drawing and effect together, as a mission's removal | the nebula's update deletes it once its timer is below zero |
| `lifeTimer` on a nebula class below 0 | every profile | stayed | goes on its first update | the timer is below zero from the start |
| `effectRadius` outside STA64's band (10 to 5000) on a nebula | every profile | replaced by STA64's default reach | taken as written | the engines apply no clamp |
| `effectRadius` 0 on a nebula | every profile | STA64's default reach | no effect at all, not even at the centre (still drawn, at STA64's own size) | 0 skips the area effect |
| no `effectRadius` in the chain (nebula, ion storm, utritium ball) | every profile | STA64's defaults (a nebula's reach, a ball or storm's damage radius) | 0: no effect (inferred: the class constructor writes no default); shipped data always sets it where it matters | no engine default |
