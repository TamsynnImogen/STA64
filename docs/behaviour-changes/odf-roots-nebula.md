# PR #2196: Nebulae run out by their lifeTimer and reach as far as their effectRadius says

Evidence grade: read from the executables, static (every game; the Fleet Operations engines and Roots run the same routines), unless the row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `lifeTimer` on a nebula class above 0 (map-placed or a script's nebula unit) | every profile | the nebula stayed for the whole game | it goes at the end of the update after its timer (game time) drops below zero, that update's effects still applied: drawing and effect together, as a mission's removal | the nebula's update deletes it once its timer is below zero |
| `lifeTimer` on a nebula class below 0 | every profile | stayed | goes at the end of its first update | the timer is below zero from the start |
| `effectRadius` outside STA64's band (10 to 5000) on a nebula | every profile | replaced by STA64's default reach | taken as written | the engines apply no clamp |
| `effectRadius` 0 on a nebula | every profile | STA64's default reach | covers only a grid cell whose centre is exactly the nebula's position (still drawn, at STA64's own size) | the nebula grid takes the cells whose centre lies within the radius |
| no `effectRadius` in the chain (nebula, ion storm, utritium ball) | every profile | STA64's defaults (a nebula's reach, a ball or storm's damage radius) | 0 (inferred: the class constructor writes no default): a storm or ball reaches no craft, a nebula as the row above | no engine default; an ion storm's or ball's craft search skips 0 |
| station site where an expired nebula stood | every profile | (no nebula expired) | free to build on, as after a mission's removal | STA64's choice, as for a removed nebula; the original's site grid after a removal is not traced |
