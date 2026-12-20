# Stuck-order watch by game time (PR #2375)

## Follow-ups

- [ ] Stuck-order watch: one replan per order; a ship pinned at a second place after recovering ends after the second window. Allow a second keep-out once the first one was passed, if playtests show the need.
- [ ] Stuck-order watch: a route that gets longer mid-order (a station built across it, an orbiting station) counts no progress until the ship is back below its best; that may cause one needless replan. Rebase the best on a planner change if playtests show it.
- [ ] Stuck-order watch: windows of 20 s and 40 s and the 400-unit keep-out are STA64's tuning (not measured); check them on the bench against the originals' recovery times.
- [ ] Stuck-order watch: a ship slowed by a nebula to a crawl just above the held speed, or a colonizer or miner held still with a fixed target, is not excused; check whether any stock content does this.
