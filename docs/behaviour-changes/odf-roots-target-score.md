# PR #2180: Roots keys: target score and beneficial specials, as in the original

Evidence grade for every row: read from the executable and the three Fleet Operations hooks,
static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `attackPower` target score | Fo3, FleetOps4, Fo4 | `attackPower` over current shields, or `attackPower` alone below one point of shields (the stock rule) | `attackPower` over current hull plus current shields, no low-shield case | the hooks patch the engine's score |
| `attackPower` below zero | Sta2Classic, Fo3, FleetOps4, Fo4 | read as zero | kept as written (magnitude capped at one million); besides the target score it now reaches the stock freighter threat map (`economy/node_choice.rs`), the computer special-use power sums and target values (`specials/automatic/utility.rs`) and the Fleet Operations select-voice ratio (`audio/voices.rs`, float: a zero or negative sum gives the hard or easy line, as the engine's float division does); Armada I and Native still read it as zero, so the Armada I AI tally (`sta_ai` `a1_goals.rs`) is unchanged | no Armada II family engine clamps the value |
| best-score floor | Sta2Classic, Fo3, FleetOps4, Fo4 | any score could be the best target | a score of -1 or less is never picked: an idle or moving craft holds its fire at such a unit; an attack without a target takes the nearest one instead | the engine's best slot starts at -1 and must be beaten strictly |
| regular weapons while a commanded special is held | Sta2Classic, Fo3, FleetOps4, Fo4 | always the idle pick (best-scoring enemy, or none) | the special's unit target when the special is not `beneficial`, the target is visible to the owner and the craft does not hold its fire; stock Armada II also for a computer player's craft whatever the special; otherwise the idle pick. So a craft closing in on such a target out of its weapons' reach no longer fires at other enemies in reach (Sta2Classic, Fo3, FleetOps4; Fo4 keeps its opportunity fire) | the engine's current-target choice for a commanded special, and the hooks' removal of the computer-player case |
