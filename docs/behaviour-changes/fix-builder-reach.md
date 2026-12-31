# PR #<number>: A builder begins at the distance its game sets

Evidence grade: read from the executable, static (stock Armada II, Roots); Fleet Operations 3 and 4 run the stock routine, which their hooks leave as it is here.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Distance from its place beside the site at which a construction rig begins | Sta2Classic, Fo3, FleetOps4 | as near as the rig's own movement data brings it: wider for a rig that turns slowly, never less than a little over its `tooCloseToTurn` | a short set distance, or within `tooCloseToTurn` once the rig has nearly stopped | the originals' rule |
| The same | Fo4 | as above | ten times the stock distance | Roots changes the constant |
| `avoidanceClass = 99` on a construction rig's class | Fo4 | no effect on building | the rig begins from any distance | Roots adds the test; the other games have none |
| Distance from its site at which a craft that turns into its station begins | Sta2Classic, Fo3, FleetOps4, Fo4 | a little over its `tooCloseToTurn`, at any speed | the short set distance, shorter still in Roots, or within `tooCloseToTurn` once it has nearly stopped | the originals' rule |
| Height difference between the builder and its place | Sta2Classic, Fo3, FleetOps4, Fo4 | not counted | counted | the originals measure in three dimensions |

STA64's own, kept for one case in these games: a builder whose steering has ended its way and that has nearly stopped begins at the distance used before, so that it does not stand for good. Armada I (not read) and Native keep the rule they had.
