# Large objects are seen by their edge (PR #2878)

## Follow-ups

- [ ] [A1] Nebulae and asteroid fields drawn by the client still count by any part of their circle in Armada I too (`render::fog_objects`, `RegionSights`, `sight_gates`); that game asks the middle of every object (read from the executable, static).
- [ ] [A2 FO Roots] An asteroid field's circle comes from a value of its own class, not from a shield ellipsoid (read from the executable, static; the key is not established). STA64 takes the size of the map's region.
