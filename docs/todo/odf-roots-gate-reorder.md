# toggle: a gate ordered at a target again (odf/roots-gate-reorder)

## Follow-ups

- [ ] `toggle`, gate weapon (`wormholegen`) that leaves `needTarget` out (the stock gates do): the engine's handler ignores a repeated order at an active toggle when the weapon's `needTarget` is off and closes the gate when it is on; the class's own default is not read, so STA64 keeps refusing. Read the wormhole generator's class default.
- [ ] `toggle`, running fusion (`fusingweapon`) ordered at a target again: the engine flips it off (in reach whatever `toggle`; out of reach with `toggle` and `needTarget` off at once and on again on arrival; executable, static); STA64 refuses. Only a fusion weapon with `needTarget = 1` (a mod) reaches it: the stock fusion takes no target.
- [ ] `toggle`, any toggled special with `needTarget = 0` explicitly and a target-taking rule (`targetLocation = 1`): the engine ignores the repeat; STA64 switches a running beam or hologram off. Check whether any content sets that pair.
