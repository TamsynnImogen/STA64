# A ship in a curved gap flies on (movement/curved-gaps-inside-the-map)

- [?] In a match on a crowded base map: ships that touch a station in a curved gap get out of it; none stands at its side for long.
- [ ] A ship whose order leads to a point deep in a wedge between stations it does not fit into stops short of it, and the order ends as blocked.
- [ ] Curved gap with shield outlines (`Round::Outlines` in `tests/map_confinement_movement.rs`): in two of eight orientations the ship still stands for about 20 seconds, until the stuck watch plans again.
- [ ] Curved gap between circular stations, ships with a short arrival distance (`most_ships_that_turn_close_leave_a_curved_gap`): from 8 of 48 starts the ship still stands. One traced start flies at full speed into the station beside it; look for a way along the gap there.
- [ ] A ship in the middle of a straight gap it just fits turns round and flies around the station, though the way ahead is free (before #2770 too): steering takes a clear way round before the straight one.
- [ ] With path planning switched off by a mission, a ship in a pocket between planets has no planned route either: it may now fly to and fro there until the stuck watch acts, where it held before. Not tested; check in such a mission scene.
