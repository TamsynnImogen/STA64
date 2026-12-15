# PR #2101: canAttack takes the player's attack order; load warnings for race case and repulsion waves

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `canAttack = 0`, player's attack order and button | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | The order was refused and the attack button hidden | The order is taken (the craft closes in and fires) and the button shows; the key still stops idle pursuit and assist, and the skirmish AI still does not count such a class as a warship | Measured (stock Armada II); every engine and hook reads the key only in the idle/stop handler and the AI (static) |
| `race` matching a race only with letter case ignored | all | Played as that race, silently | Still played as that race, with a load warning that the original games find no race and stop when such a unit is built | Measured (stock Armada II: the game stops); the case-sensitive compare read from every engine (static) |
| Repulsion wave ordnance without `segments` (or zero), or with `rays = 1` | all | Accepted silently | Still accepted, with a load warning that the original games stop when a craft carrying it is built | Measured (stock Armada II: the game stops); the two divisions read from every engine (static) |
