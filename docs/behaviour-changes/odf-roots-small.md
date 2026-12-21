# PR #2408: ODF: Roots evolution builds, ship death switch and tech-tree bypass

Evidence grade for every row: read from the executable, static (Roots from its own engine; the AI build step and the plan loader are unchanged stock routines there). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| dying phase | Fo4 (Roots) | none: a unit at zero hull was removed at once | the dying phase with Roots' own standing and moving lengths (shorter than stock) and the stock hero length; the speed test first, then the hero test | Roots' engine keeps the stock phase with its own lengths |
| `southBuffer` on a dying unit | Fo4 (Roots) | not read | a unit that dies moving fast takes the moving length only when its class value is not exactly zero, else the standing length; absent keeps Roots' non-zero default | Roots' engine tests the class value in the moving branch |
| `shipIsBuiltByShips` | every profile but Sta1Classic | not read: the computer player queued the class at a yard | the computer player builds it by a builder ship that places it; no yard queues it | the engines' AI build step sends it down the station path |
| `shipIsBuiltByEvolution` | every profile but Sta1Classic | not read | overrides `shipIsBuiltByShips`: the class is queued at a yard as usual | the AI build step tests it first |
| `checkTechnologyAvailable` left out of an AI plan | every profile but Sta1Classic | the plan kept the tech-tree test (AI builds, and replacement admission in FleetOps4 and Fo4) | the plan takes `newdefault.aip`'s value, and skips the test, as with 0, when that file does not set it either | the engine creates every plan at 0 and loads `newdefault.aip` into it before the plan's own file; a file without the line leaves the value there |
