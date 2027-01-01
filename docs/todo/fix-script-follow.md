# A mission's go command toward an object follows it

## Needs your check

- [?] A mission in which ships are sent after a moving ship (Armada II or Roots): they fly beside it, rest when it rests and do not push it or each other about.
- [?] A mission that sends ships to a wormhole or a base by script: they go through, or stop beside it, as before.
- [?] Instant Action with "Shroud Off, Fog Off": a new freighter goes to the nearest moon even if no ship has been there.

## Follow-ups

- [ ] Armada I: whether a script's go command toward an object follows it is not read; STA64 flies to where the object was when the call was made.
- [ ] Whether a go command toward a ship goes on with the ship that replaces it (rank-up, a new owner's class, replacement weapon) is not read; STA64 treats it as a guard's ward.
- [ ] A queued go toward an object (`giveOrder(Order.Go, object, true)`) is a point, where the object is at the call. What the loader's engine does with a queued object is not read.
