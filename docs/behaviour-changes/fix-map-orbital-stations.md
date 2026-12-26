# PR #2880: Orbital stations of a map stand on their planet's ring

Evidence grade: read from the executable, static, for stock Armada II (what the map entry of an orbital station holds, and that the station is placed on the ring of that planet from the first tick on); that map files name the planet this way is read from data. Only Armada II's content has orbital stations. Nothing here is measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Where an orbital station placed by a map stands | Sta2Classic, Fo3, FleetOps4, Fo4 (stations: Armada II's content only) | Where the map has it. Further than 5 units off a ring it neither circled nor earned, and its planet counted as free | On the ring of the planet its map entry names, at its bearing from the planet, however far off the map has it; it circles, earns and holds the planet's one place | The original's rule |
