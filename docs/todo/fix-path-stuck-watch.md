# Stuck-order watch by game time (PR #2375)

## Follow-ups

- [x] Stuck-order watch: one replan per order; a ship pinned at a second place after recovering ends after the second window. Allow a second keep-out once the first one was passed, if playtests show the need. (done in movement-second-replan: two replans per order)
- [ ] Stuck-order watch: every ship with a keep-out plans on its own grid, so a mass stall of more than about 20 ships rebuilds grids every tick (the grid cache holds 24). Clear the keep-out once the ship is well past it; needs a bench check of the cost.
- [ ] Stuck-order watch: an order ended mid-route in a formation raises `OrderAbandoned` for the leader only, so the followers' AI order memos stay (as before this change, but now sooner).
- [ ] Stuck-order watch: no test yet for a ship queued at a repair yard keeping its order (the exemption is in `Sim::excused_from_watch`).
