# PR #2089: Computer players scout and recycle as each game does; AI keys follow each game

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `scout` (computer player, outside missions) | Sta2Classic, Fo3, Fo4, FleetOps4, Native | A scout craft played as any warship (rally, waves) | Each computer craft with `scout` draws once, one in the AIP's `patrol_one_in_n` (two without a plan); a winner gets the scout order and no other job, and still counts toward the build list (executable and hooks, static) | The Armada II family engine sends idle scouts out this way |
| `RECYCLER` with `recycleExchangeRate` (computer player) | Sta2Classic, Fo3, Fo4, FleetOps4, Native | Computer players never used the recycle exchange | A finished computer shipyard or starbase with the flag and a positive rate changes lots of 100 of the plentiful resource into the short one when one stock is above 1200 and the other below 100 or a fifth of it (executable and hooks, static) | The Armada II family engine does this every simulation step |
| Skirmish AI save state | all | State version 3 | Version 4 adds the scout draws; older states load and draw again | Keeps a loaded game's scouts |
