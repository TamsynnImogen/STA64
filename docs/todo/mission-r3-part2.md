# Roots mission API batch R3 part 2: freighters, resources, mines and wormholes (#2028 R3, part 2)

## Needs your check

- [?] `IonStorm.state` reads Open and `timeLeft` the class's `lifeTimer` for a storm or ball no special weapon made (placed on the map or by a script): STA64 runs no life for those storms (such a ball now expires by its class timer, odf/roots-lifetime-loss), and a `timeLeft` write on one is counted.
- [?] `Freighter.droppingOff` is true from the moment a loaded freighter heads for its station until it joins the station's line; that the engine clears the flag on joining, not on reaching the berth, is read from the executable, not measured.

## Rules followed

- `Freighter.amount` and `Freighter.resource` are written raw, as the loader writes the hold: the amount is not capped by the hold size (STA64 keeps it within 0 and 1e9, and a read in the same update answers the kept value), and a freighter with no job keeps the load, or a written resource, until it is sent to mine.
- A load at or above the hold for the resource carried is a full hold, so a freighter whose written resource has no hold goes to unload; it never takes a negative amount from a node.
- Script reads in the same update answer what the sim keeps: `timeLeft` no less than 0, `orbitalOmega` as the same bearing between -pi and pi.
- `Freighter:getMaxAmount(r)` answers 0 for crew, officers and the number one past biomatter (the loader's bound check lets it through).
- An ion storm's hold is what its life leaves after growing and shrinking, so a `timeLeft` write moves only the storm's end; a shrinking storm no longer reads the counter (counted).

## Follow-ups

- [ ] A planet-shield build item and `Planet.hasShields` reading it (always false until then).
- [ ] A held orbital station stops orbiting, and `numberOfHoldingBeams` writes feed that rule.
- [ ] The wormhole name overlay shows `Wormhole.name`.
- [ ] `Planet.oldRace` keeps the last holder's race and changes with the population (needs per-race population).
- [ ] A new ion storm closes the storms it overlaps.
- [ ] `Nebula.allowConstruction` blocks or allows building in a nebula a special weapon made.
