# PR #2532: Background planet spin axis follows its up vector; ion storm mesh nodes turn in their own frames

Evidence grade for every row: read from the executable, static (stock Armada II; Fleet Operations 3.x, 4.0 Evolution
and Roots run the same routines unchanged). Armada I is not measured and keeps its earlier rule. Render only: no sim
state, digest or file format changes.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Rotation` on a tilted background planet (`planet_obj`) | A2, FO3, FO4, Roots | turned steadily about its own up axis | each step turns it in its own frame about the axis whose local components are the world components of its current up vector, so its tilt wanders (an upright planet is unchanged) | the planet's update passes its current up vector, in world components, as local-frame angles |
| `Rotation` on an ion storm | A2, FO3, FO4, Roots | the whole model turned about the storm's up axis | every mesh node turns about its own up axis, on top of its parent node's turn (null, sprite and level-of-detail nodes do not turn themselves; their children do) | the storm's update turns each mesh node in its own frame, recursively |
