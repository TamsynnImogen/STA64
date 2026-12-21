# PR #NNNN: Roots repulsion field, cloak default, aura auto-off and boarding flight

Evidence grade for every row: read from the executable, static (Roots' engine for the Roots rows, the
stock engines for the repulsion field's other profiles).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `repulsionForce` on repulsion field ordnance | every profile | pushed only when a `cannon` fired the ordnance; any other launcher class built no special | any launcher class that fires the ordnance pushes; a `launcher` flies it to its target first | the push is the ordnance's hit, whatever fires it; Roots fires it from a plain launcher |
| `unsafeCloakDistance` absent | Fo4 | read as zero: a stock cloaking device kept the shields up | the device class's nonzero default: the shields drop while cloaking | the class constructor sets that default |
| ranged affector with the auto-off `hitChanceMod` value | Fo4 | stayed on until switched off or out of special energy | switches itself off shortly before a pulse when neither its owner nor an allied craft in its scanner range was attacked within a fixed time | Roots' affector update adds that check |
| holding beam boarding party | Fo4 | boarded on the pulse | boards after a fixed flight time | Roots' holding beam hands its party a fixed travel delay; the other games hand it none |
