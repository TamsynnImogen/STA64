# PR #<number>: A clairvoyance reveals for one second outside Roots

Evidence grade: read from the executable, static (stock Armada II, Roots); the Fleet Operations 3 and 4 hooks leave the stock routine (derived).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `specialValue` of a `clairvoyance` ordnance | Sta2Classic, Fo3, FleetOps4 | how long the target is revealed | no effect: the target is revealed for one second | these engines use a set time; only Roots reads the key here |
