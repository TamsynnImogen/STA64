# Roots loader for mods: resource nodes, cargo ships, planets, colony ships and special energy (#2028 R3, part 1)

## Needs your check

- [?] `cargoName` finds the goods' key by their value among the loading station's goods (STA64 keeps the value, not the key); two goods of the same value read as the first. A resource load and the Ferengi trader's goods read "".
- [?] `currentCargo` reads 0 (`Crew`) while the hold carries goods; the engine's goods resource for a goods load is not established.
- [?] `startStation` and `destinationStation` are the two stations of STA64's trade route; that they are the engine's start and goal stations (rather than the station it is heading for now) is not established.
- [?] `nextCargo` is the resource the route loads or ships, 0 on a goods route or none.
- [?] A colony ship with no colonize order reads nil and 0 and counts a write. The engine's fields before any order are not measured.
- [?] A lower `maxSpecialEnergy` cuts the energy at once; the engine writes the raw field and the next refill clamps.
- [?] A `resources` write reads back on the next update, not at once.
- [?] `colonists` and `initialColonists` writes truncate to whole numbers, as the loader's int binding does.

## Follow-ups

- [ ] Batch R3 part 2: `Freighter.spaceRemaining` and the freighter names (`amount`, `resource`, `droppingOff`, `source`, `station`, `maxAmount`, `getMaxAmount`), `ResourceInterface.infinite`, `miner`, `orbitalStation`, `Planet.oldRace`, `hasShields` (Q6), `orbitalOmega` and `numberOfHoldingBeams` (Q5), `IonStorm`/`UtritiumBall` `timeLeft` and `state`, `UtritiumBall.owner`, `Nebula.allowConstruction`, `Mine.state`, `Wormhole.name`.
- [ ] Pin the edit tags 68 to 70 in a `command.rs` test once #2092 (65, 66) and #2082 (67) are merged.
