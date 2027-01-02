# PR #2980: A ship steers at least its radius and ten units ahead

Evidence grade: read from the executable, static (stock Armada II, Roots; the turning-circle floor is STA64's own).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| How far ahead a craft steers when its `pathLeadDistance` is absent or short | Sta2Classic, Fo3, FleetOps4, Fo4 | `pathLeadDistance` alone: such a craft steered at a point close ahead; a slow-turning one without the key could stand before a goal beside or behind it until its order was given up | its bounding radius and ten units where that is more | the originals' rule, which STA64 had for passing waypoints only |
| The same, for a turning circle wider than that | Sta2Classic, Fo3, FleetOps4, Fo4 | a craft at rest stood before a goal beside it, however far | at least the diameter of the turning circle; before a nearer goal it still stands, as in the originals | STA64's own: no ship stands before a goal it can turn to |
