# Roots mission API batch R3 part 2: freighters, resources, mines and wormholes (#2028 R3, part 2)

## Needs your check

- [?] `Planet.oldRace` reads the race of the seat that holds the planet and nil for a planet no seat holds. The engine keeps the last holder's race after a planet is lost and changes it only once the old population has gone over to the new race; STA64 has no per-race population yet.
- [?] `IonStorm.state` reads Open and `timeLeft` the class's `lifeTimer` for a storm or ball no special weapon made (placed on the map or by a script): STA64 runs no life for those storms (such a ball now expires by its class timer, odf/roots-lifetime-loss), and a `timeLeft` write on one is counted.
- [?] `Nebula.allowConstruction` reads the class's `canWeBuildInHere` until a script writes it; the write is kept and saved with the match. Map nebulae are regions with no handle, and a nebula a special weapon makes does not block building in STA64, so the switch changes nothing yet.
- [?] `PlanetMiningBase.numberOfHoldingBeams` counts the holding beams on the station; a write sets the count, saved with the match (later beams add to and leave it). STA64 has no rule that stops a held orbital station.
- [?] `Wormhole.name` is kept and saved with the match; no HUD text shows it yet.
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
- [ ] `Mine.state` once mines have script handles (R5).
- [ ] `Nebula.allowConstruction` blocks or allows building in a nebula a special weapon made.
