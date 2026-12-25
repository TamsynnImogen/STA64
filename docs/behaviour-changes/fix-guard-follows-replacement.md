# PR #0000: Guards follow a ward that is replaced

A replacement weapon (or a mission script's `ReplaceObject`) swaps a ship or station for another object. STA64 ended the order of every craft that guarded the old one, so guards of ships that change class on their own were left behind.

Evidence grade: read from the hooks of Fleet Operations 3.x, 4 and Roots, static; not measured in a running game. Armada I, stock Armada II and Native do not change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Guards of a replaced ship or station, `replacementRegisterAsNew = 0` or `ReplaceObject` | Fo3, FleetOps4, Fo4 | The guard order ended and the guards stopped | The guards go on with the first new object, at the offset they had | The hooks look up the object that goes on under the old one's log entry |
| The same, `replacementRegisterAsNew` absent or `1` | Fo3, FleetOps4, Fo4 | The guards stopped | No change | The new object has an entry of its own |
| Guards of an object that made a replacement and stayed (`replacementKeepOwner = 1`, `replacementRegisterAsNew = 0`), when it is lost later | Fo3, FleetOps4, Fo4 | The guards stopped | The guards go on with the object it made | The same look-up in the hooks |
| A guard order that names a ship or station already replaced | Fo3, FleetOps4, Fo4 | Refused | Given for the one that took its place | The hooks look the ward up on every update |
