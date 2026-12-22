# PR #2501: Background spin direction and class; beam scales unclamped

Evidence grade for every row: read from the executable, static (stock Armada II; Fleet Operations 3.x, 4.0 Evolution
and Roots run the same routines unchanged, their hooks do not touch them). Armada I is not measured and keeps its
earlier rules. Content digest: unchanged (`shot_scale` is not digested).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Rotation` direction | A2, FO3, FO4, Roots | a positive value turned a background planet or black hole clockwise seen from above | counter-clockwise | the engine's turn is counter-clockwise from above in its left-handed frame; the Z mirror and the display handedness cancel |
| `Rotation` class | A2, FO3, FO4, Roots | a generic background object (`background_obj`) spun; the background planet class (`planet_obj`) did not | `planet_obj` and the black hole spin, a `background_obj` stands still | only those two classes have a per-update spin; the generic class's update does nothing |
| `Rotation` on an ion storm | A2, FO3, FO4, Roots | no spin | spins clockwise by `Rotation` radians per update (default 0.02), whole model about its up axis (INTERIM cadence: one step per sim tick; the original steps per drawn frame) | the storm's update applies the key |
| `lengthScale` / `radiusScale` of zero or below | A2, FO3, FO4, Roots | replaced by the class default | used as given: zero draws nothing, negative `lengthScale` mirrors the beam away from the target, negative `radiusScale` rolls it (drawn outcome INTERIM, inferred) | no class clamps the value |
| Borg bore `lengthScale` / `radiusScale` absent | A2, FO3, FO4, Roots | 5.0 and 2.5 | 0 and 0: the bore draws nothing | the class's defaults are zero |
