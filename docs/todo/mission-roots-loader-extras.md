# Roots loader extras: vectors, entity, player, race and wormhole fields (#2028 R1)

## Follow-ups

- [x] `Vector.cross` keeps the loader's wrong x component. A mod-facing opt-in for the correct cross product (a flag a mod declares) is not added yet (#2028). (accepted: Bug-compatible Vector.cross kept; opt-in later)
- [x] `Vector`: `==`, unary `-` and `tostring` are STA64 additions; the loader compares instances by identity and has no unary minus. Decide whether to keep them (#2028). (accepted: Vector operator additions are harmless extras awaiting decision)
- [ ] `Craft.shieldsValue =` keeps shields within the maximum; the loader writes the raw value, which may exceed it (#2028).
- [ ] `Entity.specialEnergyValue =` (the loader's setter writes the maximum) needs a maximum special energy edit (R3, #2028).
- [ ] `Player:getAmountTraded` of dilithium, metal and crew answers 0 and is counted: the sim tallies latinum deliveries only (#2028).
- [ ] `Wormhole.owner` and `deleteOnTransport` read back what a Roots script wrote; the gate team and switch set by Armada II calls are not in the view. `status` of a gate STA64 does not animate reads Open (not measured) (#2028).
- [ ] `Entity.hide` reads back what a Roots script wrote; the sim's hidden flag is not in the view (#2028).
- [ ] `Game.updateTime` gates timers, condition monitors and the registered callbacks. Entity hooks, event monitors and text input still run every tick, because they read that tick's events; the loader gates them too (#2028).
- [ ] `Race.repairStrength` of a race ODF without the key reads 0, and `instantActionSlot` of a race with no place in the setup list reads -1; the engine's defaults are not measured. The race values are not in the content digest (#2028).
- [x] `Debug.commandLine` is always `""`; a script that detects its mod through it sees none (#2028). (accepted: Debug.commandLine empty is acceptable)
