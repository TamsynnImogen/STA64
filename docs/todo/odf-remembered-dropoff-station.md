# Remembered drop-off station (odf/remembered-dropoff-station)

## Needs your check

- [?] Bench (#1772), stock Armada II: a half-loaded freighter of a human team, two own mining stations, right-click the farther one: it should fly there and unload, then mine the node nearest that station. Read from the executable, not run on the bench.
- [?] Bench (#1772), Roots: the same with no node on the map, then hand the farther station to another seat on the way: the freighter should stop with its load aboard (part load at once; a full hold after turning towards the nearer station for one update). With a moon of the carried resource beside it, a full hold should mine nothing and unload at the nearer station. Read from the executable, not run on the bench.

## Follow-ups

- [ ] A computer player's freighter drops its node when it reaches the station to unload, and picks a new node from there after unloading (read from the executable, static). STA64 keeps the node; only the remembered station follows the engine there (forgotten after the unload).
- [ ] Mine order on an enemy mining station, starbase or trading station: the engines take the remembered-station path before the ships-weapon attack, so a freighter with such a weapon only remembers the station (read from the executable, static). STA64 still attacks with the weapon first (`economy::ships`).
- [ ] The stock and other Armada II family engines run their no-node mining step every tick on the way to a station; STA64 re-checks the remembered station each tick there but not "no station left, pick a node" (a stock freighter whose only station is lost on the way waits with its load instead of mining on).
- [ ] Empty freighter's carried resource for the right-click test: the engine keeps the last resource it carried; STA64 counts the class's first hold once the job record is gone (interim).
- [ ] Armada II `Mine(unit, craft)`: the engine passes any live object, so a craft target gives the salvage attack; STA64 still turns it into Mine without a node (interim).
- [ ] A computer player's idle freighter: the engine's stop handler re-orders Mine without a node, which forgets the remembered station (read from the executable, static). `sta_ai` re-orders Mine at a node instead, so a station a script set stays remembered.
