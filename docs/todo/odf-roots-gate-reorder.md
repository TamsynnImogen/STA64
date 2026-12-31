# toggle: a gate ordered at a target again (odf/roots-gate-reorder)

## Follow-ups

- [ ] `toggle`, gate weapon (`wormholegen`) that leaves `needTarget` out (the stock gates do): the engine's handler ignores a repeated order at an active toggle when the weapon's `needTarget` is off and closes the gate when it is on; the class's own default is not read, so STA64 keeps refusing. Read the wormhole generator's class default.
