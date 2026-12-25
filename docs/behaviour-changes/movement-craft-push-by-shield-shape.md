# PR #2792: Craft push each other apart by their shield shape

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| when two craft touch, and how far they push each other apart (`shieldPad`, model shape, `scaleSOD`) | Sta2Classic, Fo3, FleetOps4, Fo4 | each craft was a sphere of its model's radius round the model's origin, without `shieldPad` | each craft is its padded shield ellipsoid, turned with it, round the middle of its model; the overlap is measured along the line between the two middles | the rule of the original (read from the executable, static) |
