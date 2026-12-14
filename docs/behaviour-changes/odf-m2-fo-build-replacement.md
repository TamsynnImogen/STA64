# PR #1996: FO build and replacement keys from sweep slice M2 follow each game

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `invincible` | Fo3, FleetOps4, Fo4, Native | Not read: the object took damage like any other | The object takes no damage from hits, nebulae or damage specials, and a script cannot lower its hull; it stays a target (executable and hooks, static) | The hooks copy the class flag into the engine's per-object invincible state |
| `priorityBuild` | Fo3, FleetOps4, Fo4, Native | A job of the class joined the back of the queue | With two or more jobs queued it goes behind the job in progress, in front of an unstarted head (hooks, static) | The hooks re-queue the jobs behind the active one after it |
| `originalClass` | Fo3, FleetOps4, Fo4, Native | A double click took own on-screen units of the same def only | It also takes craft whose ODF or own `originalClass` is the clicked craft's `originalClass` (its own ODF when it has none) (hooks, static) | The hooks replace the on-screen select with that match |
| `transferExtraWeapons` | Fo3, FleetOps4, Fo4, Native | Extra-weapon effects ended with the replaced object | Default on: they are recreated on each new object; `0` drops them (hooks, static) | The hooks copy them at creation |
| Default rally point at the map edge | Sta2Classic, Fo3, FleetOps4, Fo4 | A point past the edge was reversed and then clamped into the map | Reversed with no clamp: a reversed point still outside stays there (executable, static) | The engine negates the axis and takes the point again, with no clamp |
