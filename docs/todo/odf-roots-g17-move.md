# ODF: move goal, depth and collision radius per game (wp/odf-roots-g17-move)

## Follow-ups

- [x] Guard order and the `avoidanceClass` follow branch: the original's guard keeps its station through the same offset routine as formation followers, so a station point inside a stopped outsider is displaced while the ward has an order and held while it is idle (read from the executable, static). STA64's guard station is its own authored interim (LUA-39) and takes neither. Tracked: #2233. (done: branch `odf/guard-station`; the Armada II family guard keeps the original's station and takes the follow branch on it)
- [ ] `collisionRadius`, Roots AI agent gate and escort goals: the original also gives a gated miner, rig or trade freighter no escort goal. STA64 has no Armada II family escort goals yet; if they arrive, skip gated wards in Fo4 (read from the executable, static). Tracked: #2050.
