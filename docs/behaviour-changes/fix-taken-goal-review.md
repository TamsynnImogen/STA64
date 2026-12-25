# PR #2825: A small ship sent onto a much larger parked one has arrived too

Evidence grade: STA64's own rule, not measured in the originals. Armada I and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Plain move whose goal a parked craft stands on (#2813) | Sta2Classic, Fo3, FleetOps4, Fo4 | A ship had arrived only within three of its own lengths of the goal; on the middle of a craft more than five times its size it never got that near, and pressed on until its order ended | Touching the craft on the goal is enough | It cannot get nearer |
| The same for a ship that follows in formation | Sta2Classic, Fo3, FleetOps4, Fo4 | Its order was ended and given again, over and over, so the stuck-order watch never ended it | The rule leaves it alone while it follows. Once its leader has arrived, the watch takes a ship steering at its place out of the group, and the rule holds; one on a way of its own to its place keeps its order until the watch ends it | No order may go on without end |
| Parked craft that hold no other craft off (`avoidMe = 0`, inside a wormhole, warping in) | Sta2Classic, Fo3, FleetOps4, Fo4 | Counted as parked on the goal | Do not count | A ship flies through them to its goal |
