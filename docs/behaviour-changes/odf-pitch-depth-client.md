# PR #2494: Map depth: orders, camera and computer players take the selected pitch pair

Evidence grade: read from the executable, static (Armada II; Fleet Operations 3.x, Evolution and Roots derived).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| order-point lift clamp, minimap order height | Sta2Classic, Fo3, FleetOps4, Fo4 | always the plain `SHIP_COMBAT_*` pair; an entry missing from the header gave Armada I's own default | the pair the match's map depth selects; a missing entry takes the Armada II executable's own value | the engine's height bounds follow the map depth |
| computer players' fleet height bounds | all profiles with a skirmish AI | the plain pair | the pair of the map depth the match counts | the simulation clamps to that pair |
| `Map.min.y` / `Map.max.y` in a scripted mission | Sta2Classic, Fo3, FleetOps4, Fo4 | an entry missing from the header gave Armada I's own default | the Armada II executable's own value (a mission always counts the normal depth) | same default as the simulation |
