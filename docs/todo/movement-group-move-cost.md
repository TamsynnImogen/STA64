# Pathfinding: a large group move does not rebuild every search field each tick (#2669)

## Follow-ups

- [ ] The tick in which a very large group move is ordered is still long: every follower's goal is searched for the first time at once. Spread it: search at most a few new fields a tick, in id order, and let the craft still waiting fly the way the group's leader takes until their turn. The limit must count searches the order asks for, not cache misses, or a cold cache (after a load) would route differently from a warm one (#2669).
