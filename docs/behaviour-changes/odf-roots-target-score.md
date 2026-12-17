# PR #2180: Roots keys: target score and beneficial specials, as in the original

Evidence grade for every row: read from the executable and the three Fleet Operations hooks,
static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `attackPower` target score | Fo3, FleetOps4, Fo4 | `attackPower` over current shields, or `attackPower` alone below one point of shields (the stock rule) | `attackPower` over current hull plus current shields, no low-shield case | the hooks patch the engine's score |
| `attackPower` below zero | every profile | read as zero | kept as written (magnitude capped at one million) | no engine clamps the value |
| best-score floor | Sta2Classic, Fo3, FleetOps4, Fo4 | any score could be the best target | a score of -1 or less is never picked: an idle or moving craft holds its fire at such a unit; an attack without a target takes the nearest one instead | the engine's best slot starts at -1 and must be beaten strictly |
| regular weapons while a commanded special is held | Sta2Classic, Fo3, FleetOps4, Fo4 | always the idle pick (best-scoring enemy, or none) | the special's unit target when the special is not `beneficial` and the target is visible to the owner; stock Armada II also for a computer player's craft whatever the special; otherwise the idle pick | the engine's current-target choice for a commanded special, and the hooks' removal of the computer-player case |
