# PR #2471: race colour keys, shield-inversion drain, Roots pulse interval

Evidence grade for every row: read from the executables, static (stock Armada II; the
Fleet Operations builds and Roots run the same routines, Roots with the pulse-timer
difference stated).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `drainRate` (shield inversion) | A2, FO3, FO4, Roots | a tick drained what shields were left, even less than the tick's amount, and the beam went on until nothing was left | a tick drains only when the target's remaining shields cover the whole tick's amount; otherwise it drains nothing and the beam ends | the engine compares the target's shields with the tick's amount before it drains |
| `timeBetween` (ranged affector pulse ring) | Roots | the ring pulsed every `timeBetween` | the ring pulses an eighth of a second sooner than `timeBetween` | Roots' pulse timer runs at twice its rate through its last quarter second |
