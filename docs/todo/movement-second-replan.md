# Pathfinding: a ship held up at a second place plans again

## Follow-ups

- [ ] A formation follower waiting on an idle leader whose slot moves away from it: the watch follows the slot, but the least way left so far stays, so a slow ship that flies well can count as without headway and leave the formation after 20 s. Its order does not end wrongly, because the replan starts the measure anew. Do not add the slot's shift to the least way: then every nudge of the leader would count as headway.
