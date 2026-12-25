# A ship in a curved gap flies on (movement/curved-gaps-inside-the-map)

- [?] In a match on a crowded base map: ships that touch a station in a curved gap get out of it; none stands at its side for long.
- [ ] A ship whose order leads to a point deep in a wedge between stations it does not fit into stops short of it, and the order ends as blocked.
- [ ] Curved gap with shield outlines (`Round::Outlines` in `tests/map_confinement_movement.rs`): in two of eight orientations the ship still stands for about 20 seconds, until the stuck watch plans again.
