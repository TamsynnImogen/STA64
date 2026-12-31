# PR #0000: Special weapons light the hulls, and lights hold still when the camera moves

Read from the executables, static. Stock look only.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| point lights lighting the hulls at once | all | the sixteen nearest the camera, so lights switched on and off as it moved | every light that reaches a hull; a buffer of 512 in view and 32 at one place, the last shots left out beyond that | the engine walks all its lights, without a limit; both bounds are STA64's |
| `lightColor` of a psionic disruption or clairvoyant link | Sta2Classic, Fo3, FleetOps4, Fo4 | gone with the ribbon | stands at the firing hardpoint until the special ends | the ordnance stays there while the special runs |
| `lightColor` of a shot whose class has no stock drawing | all | no light | lights along the flight, a beam from its start | every live ordnance carries its light |
| `lightColor` of a repulsion wave | all | no light | stands where it was fired for the ordnance's `lifeSpan` | the ordnance itself does not move (taken for Armada I) |
| `lightColor` of a nebula creator | Sta2Classic, Fo3, FleetOps4, Fo4 | no light | lights from the cloud's centre while the cloud stands | as above; the exact place is INTERIM |
| wave lights' clock | Sta2Classic, Fo3, FleetOps4, Fo4, Native | game time: stood while paused, followed the game speed | real time | the engine's wave reads the wall clock |
| speed boost, psionic insanity, enhanced cloak | Sta2Classic, Fo3, FleetOps4, Fo4, Native | no light on the hull | a wave light each, of a fixed shape and colour | the engine puts one on each |
| nebula out of sight | all | lit hulls and went on pulsing | lights nothing, its phase stands | what is drawn is a last-seen copy, which has no light (Armada I not read, takes the same rule) |
