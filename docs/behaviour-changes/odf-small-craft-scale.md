# PR #2495: Small craft are drawn enlarged in the Armada II family

Evidence grade: read from the executable, static (the growth rule, the camera condition, the header defaults and the shield draw's factor); the instance radius and the original's picking against a grown craft are not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `cfgMIN_STRATEGIC_VIEW_OBJECT_RADIUS`, `cfgMAX_STRATEGIC_VIEW_OBJECT_SCALE` | Sta2Classic, Fo3, FleetOps4, Fo4 | every craft and station drawn at its model's size | one whose model radius is below the minimum is drawn larger by the minimum over its radius, at most the maximum, while the normal camera is on; its selection ring or bubble, bars, strategic-icon switch and click radius follow the drawn size | the engine registers this growth for every craft when it is created |
| shield caps and shields-down drawing of a grown craft | Sta2Classic, Fo3, FleetOps4, Fo4 | at the craft's own size | times the growth; under Fo4 also times a positive `shieldScale` | the shield draw multiplies by the craft's drawn scale, and the Roots build by the key there |
| second cap on one grown craft in a frame | Fo4 | (no growth) | the key applies once per cap, the model never takes it | the original multiplies the craft's scale in place, which compounds over caps; not copied |
| negative `shieldScale` | Fo4 | used as given: the beam shell and selection bubble turned inside out | counts as absent (1) | STA64's rule for data no shipped content sets; the engine skips only an exact zero |
