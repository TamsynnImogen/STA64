# PR #2528: Toggle repeats out of reach and the transwarp drive's 3-D front

Evidence grade: read from the executable, static (Armada II family; the Fleet Operations hooks and the Roots engine leave both paths unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `initialDistance` (transwarp drive) | Sta2Classic, Fo3, FleetOps4, Fo4 | The caster was ordered `initialDistance` ahead along its flat heading, at its own height. | The caster is ordered `initialDistance` ahead along its 3-D front: a pitched craft is sent up or down its nose. | The drive is placed along the caster's front vector. |
| `toggle`, targeted repeat out of reach | Sta2Classic, Fo3, FleetOps4, Fo4 | When the shot timer dropped the switch-off, or the special could not fire now (energy, ammunition, cooldown), the order ended. | The order is held: the craft closes in and triggers the special once in reach (a switch-off of a still-running beam, dropped again while its timer runs, or a shot at the new target when ready); the order is then spent. | The order path keeps an out-of-reach order and asks no readiness. |
