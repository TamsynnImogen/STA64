# PR #2119: Armada I empty pool, cloak and nebula pool, Roots point defence under cloak and collisionRadius follow the bench

Evidence grade for every row: measured on the original (bench batch 5, #1772), Armada I unless the row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| empty health pool (`shieldDelay`) | Sta1Classic | the pool regenerated on the next tick after any hit | a hit that empties the pool, and each later hit at empty, holds regeneration for `shieldDelay`; a hit above zero causes no wait | #883, #790 |
| health pool under the stock cloak | Sta1Classic | the pool stayed and regenerated under the cloak | it reads zero from the engage to the end of the decloak and is back at its earlier value in one step, no recharge | #1739; the engage and decloak halves are interim (only the full cloak was measured) |
| health pool in a `disableShields` nebula | Sta1Classic | the shield field was zeroed (Armada I units have none), the pool was untouched and regenerated | the pool reads zero inside and is back at its earlier value on the first tick outside, no wait, no recharge | #1775, #1483 (measured twice) |
| point defence under a full cloak | Fo4 | held with the other weapons when the cloak holds them | keeps firing while fully cloaked | #1739, #1971 (an ordinary cloaker and the fire-from-cloak class) |
| `collisionRadius` | Sta1Classic | a positive value replaced the unit radius (collision, avoidance, range) | never used as a size; the model radius stays | passing ships cleared a craft with a large value exactly as without (#1765); the field it sets is read only by an avoidance test the stock header switches off (static) |
