# Stuck-order watch by game time (PR #2375)

## Follow-ups

- [x] Stuck-order watch: one replan per order; a ship pinned at a second place after recovering ends after the second window. Allow a second keep-out once the first one was passed, if playtests show the need. (done in movement-second-replan: two replans per order)
- [ ] Stuck-order watch: the way left mixes two measures, the straight distance while the leg is clear and the cost along the route while it is blocked. A switch from clear to blocked mid-order (a station built across the leg, an orbiting station, a nebula coming into the way) leaves the best at the smaller straight distance, so the ship counts no progress until it is back below it, which may cause one needless replan on a legitimate detour (the replan resets the best, so it never ends the order by itself). Moving the best up on a large jump was left out because a pinned ship whose leg flips between clear and blocked would then count progress for ever; revisit if playtests show needless replans.
- [ ] Stuck-order watch: windows of 20 s and 40 s and the 400-unit keep-out are STA64's tuning (not measured); check them on the bench against the originals' recovery times.
- [ ] Stuck-order watch: a ship slowed by a nebula to a crawl just above the held speed, or a colonizer or miner held still with a fixed target, is not excused; check whether any stock content does this.
- [ ] Stuck-order watch: every ship with a keep-out plans on its own grid, so a mass stall of more than about 20 ships rebuilds grids every tick (the grid cache holds 24). Clear the keep-out once the ship is well past it; needs a bench check of the cost.
- [ ] Stuck-order watch: an order ended mid-route in a formation raises `OrderAbandoned` for the leader only, so the followers' AI order memos stay (as before this change, but now sooner).
- [ ] Stuck-order watch: a pinned attacker with a fixed approach goal has its target cleared every 60 s and the AI forgets the order although the attack goes on; circling and ranged attackers re-aim every tick and are in effect not watched.
- [ ] Stuck-order watch: no test yet for a ship queued at a repair yard keeping its order (the exemption is in `Sim::excused_from_watch`).
