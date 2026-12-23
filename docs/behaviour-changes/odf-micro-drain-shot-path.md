# PR #2546: Micro drain shot leads its target and flies on when it loses it

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| micro drain flight (sim) | Sta2Classic, Fo3, FleetOps4, Fo4 | stepped straight at its target's current place each tick | turned to its target led by the target's velocity each tick; hits within one step or where its step crosses a raised shield (ordnance not ignoring shields) | the engine re-aims the shot with its lead every tick before it moves |
| micro drain lost target (sim) | Sta2Classic, Fo3, FleetOps4, Fo4 | followed a phase cloaked or hidden target and hit it; dropped at once for a dying target | lost for good when the target is gone, phase cloaked, or hidden in a hiding nebula from a live shooter outside one (no hit); a dying target is still followed and the hit ends the shot with no drain | the engine's target lookup drops those targets and its hit ends the shot |
| micro drain hit (sim) | Sta2Classic, Fo3, FleetOps4, Fo4 | refused at the hit when the relation, target mask or stasis no longer allowed it | the drain is put on the craft it reaches without those tests | the engine's hit tests only that it reached a craft |
| micro drain drawing | Sta2Classic, Fo3, FleetOps4, Fo4 (Stock look) | straight line from launch; without `lifeSpan` ended when its target was gone or dying | follows the sim's rule: leads its target, waits on the aim point for the hit, flies straight on once the target is lost (without `lifeSpan` with no time limit) | same reading |
