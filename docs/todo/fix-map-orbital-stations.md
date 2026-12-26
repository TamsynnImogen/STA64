# Orbital stations of a map (fix/map-orbital-stations)

- [ ] Armada II family: a station keeps its planet for good in the original: moved off the ring by a script it is back on it the next tick, and it blows up when its planet is gone (read from the executable, static). STA64 finds the planet by the ring (`production/orbit.rs`, `on_ring`, within 5 units), so a station a script moves away stays there. Needs the planet in the station's own state; check first whether any script does it.
- [ ] Armada II family: an orbital station whose map entry names no planet that takes one: the original cannot load such a map (it reads through a null planet, read from the executable, static). STA64 leaves the station where the map has it, without a warning; the map editor could say so.
- [?] In a campaign mission of stock Armada II with an enemy orbital station: it circles its planet from the start of the mission, in the original as in STA64.
