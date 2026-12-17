# PR #2183: Roots keys: lifetimes, loss costs and immortality, as in the original

Evidence grade: read from the executable and the hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `destroyed*Cost` on a black-hole loss | Fo3, FleetOps4, Fo4 | A craft a black hole swallowed cost its owner nothing (and Roots kept its officer-cap share). | The owner pays (or is refunded) the destroyed cost and loses the officer-cap share once, as for any other destroy; a unit already dying is not charged again. | The black hole's kill reaches the hooks' destroy routine, which charges the cost. |
| `lifeTimer` on a utritium ball (`u_ball_obj`) | Sta2Classic, Fo3, FleetOps4, Fo4, Native | Only a hidden ball expired by it, one update after the timer; a visible ball, or one with `lifeTimer` 0 or absent, stayed forever. | Every ball goes in the update its timer runs out, hidden or visible; one with 0 or no key goes on its first update. A ball a special weapon made keeps the weapon's field timer alone. | The ball's own update counts the timer down and expires it at zero, whatever its visibility; 0 is permanent only for nebulae and Roots latinum objects. |
| `lifeTimer` on any other class (pods, craft) | every profile | A hidden object of any class with a `lifeTimer` expired by it. | No effect: only `autoExpireTime` (Fleet Operations hooks) ends such an object. | No engine or hook reads `lifeTimer` on those classes; no shipped data relies on it. |
| `autoExpireTime` on a utritium ball | Fo3, FleetOps4, Fo4, Native | A ball with the key expired by it instead of its `lifeTimer`. | The ball lives by its `lifeTimer` alone. | The hooks count `autoExpireTime` down on craft classes only; the ball is none (no shipped ball sets the key). |
