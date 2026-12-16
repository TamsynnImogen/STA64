# Remembered drop-off station (odf/remembered-dropoff-station)

## Needs your check

- [?] Bench (#1772), stock Armada II: a half-loaded freighter of a human team, two own mining stations, right-click the farther one: it should fly there and unload, then mine the node nearest that station. Read from the executable, not run on the bench.
- [?] Bench (#1772), Roots: the same with no node on the map, then hand the farther station to another seat on the way: the freighter should stop with its load aboard (part load at once; a full hold after turning towards the nearer station for one update). With a moon of the carried resource beside it, a full hold should mine nothing and unload at the nearer station. Read from the executable, not run on the bench.

## Follow-ups

- [ ] A computer player's freighter drops its node when it reaches the station to unload, and picks a new node from there after unloading (read from the executables, static; the same drop-off step in every Armada II family engine). STA64 keeps the node while the skirmish AI names its nodes; tracked in odf-mine-order-differences.
- [x] Mine order on an enemy mining station, starbase or trading station: the freighter only remembers the station, no ships-weapon attack (read from the executable, static). Done in odf/mine-order-differences.
- [x] The stock and other Armada II family engines run their no-node mining step every tick on the way to a station: a freighter whose station is lost on the way takes the nearest other one, or picks a node and mines on with its load (read from the executable, static). Done in odf/mine-order-differences.
- [ ] Empty freighter's carried resource for the right-click test: the engine keeps the last resource it carried; STA64 counts the class's first hold once the job record is gone (interim).
- [x] Armada II `Mine(unit, craft)`: the engine passes any live object, so a craft target gives the ships-weapon attack (read from the executable, static). Done in odf/mine-order-differences; without an attack the freighter mines on without a node (inferred).
- [x] A computer player's idle freighter: the engine's stop handler re-orders Mine without a node, which forgets the remembered station (read from the executable, static). Done in odf/mine-order-differences: where its mining step finds no node its work does not end; it unloads any load at a station that takes it, else forgets the station and looks for a node every update.
