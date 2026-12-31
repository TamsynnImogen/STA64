# A ship on its way to a repair yard is watched (PR #2952)

## Follow-ups

- [ ] [A2 FO Roots] A computer fleet's attack orders take a ship off its repair trip in the originals, unless it is at the yard already; the order comes once for each target and again whenever the fleet looks for targets anew (read from the executables and hooks, static). STA64's fleets leave ships on a repair trip alone (`Step::orderable`, `sta_ai` `skirmish/fleets.rs`; interim, see `ai-fleets.md`). Needs a second reader first: it changes how computer fleets fight, in Roots most of all.
- [ ] The planner can aim a ship at the middle of a free cell that lies within the ship's own arrival distance: `nav::plan` returns it when start and goal fall into one cell, before its guard for such points (`lead`) is asked. The flight model takes the point for reached and halts, every tick, until the stuck-order watch helps. Seen with a very large ship in a pocket between a yard and the map edge.
- [ ] In a yard's line the second ship can wait so close to the dock entry that the first cannot reach it, when the first comes in later or from the side. The stuck-order watch now ends the first ship's trip after a minute and the second moves up; better would be a waiting place that leaves the entry free. Seen once in a computer game.
- [ ] A docked ship whose repair can never be finished (crew missing and none left in the pool) holds a yard's line for good, as before this change.
- [ ] (Follow-up of #2878) A cloaked ship that is revealed only at its edge has no test in the siege fleet's target check.
- [ ] (Follow-up of #2878) [A1] Not read: how the computer player's siege fleet treats a target seen by its middle or its edge.

## To check

- [?] Send a very large damaged ship to a yard from a spot between the map edge and a row of stations: it should get out over the stations and be repaired.
- [?] Send nine damaged ships to one yard: they should wait in line, however long it takes, and none should drop out.
