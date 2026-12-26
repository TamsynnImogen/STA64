# A ship that fell behind its formation flies on from a solid over its point (PR #2841)

## Follow-ups

- [ ] Formation moves: when a ship's place at the end of the move lies deep inside a wide solid (an asteroid field), the ship stops at the edge nearest to that place, which can be far from the others. Sent alone it would reach the destination. Seen once with nine very large ships in Roots. A place beside the leader, clear of solids, would bring it in.
- [ ] Formation moves: the same for a ship's own point covered by a solid at the edge of the map. Steering then moves the point along the map's edge, and the ship is still not seen as having reached it (read from the code, not seen).
- [ ] Formation moves: the same for a ship's own point that is free but closed in by solids. The planner ends the move at the nearest place the ship can reach, and the group can still end without the ship (read from the code, not seen).
