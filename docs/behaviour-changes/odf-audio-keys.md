# PR #2498: Audio: Doppler shift and hitSound by class

Evidence grade: read from the executable, static (the Doppler formula itself: not measured).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `hitSound`, special weapon of an ordnance class outside the engine's list | Sta2Classic, Fo3, FleetOps4, Fo4 | played its `hitSound` | plays its impact cue instead | the engine plays the hit sound only from those classes' own hits |
| `hitSound`, listed ordnance class with `special` off | Sta2Classic, Fo3, FleetOps4, Fo4 | impact cue | plays its `hitSound` | the class decides, not the flag |
| positional sound pitch | Sta2Classic, Fo3, FleetOps4, Fo4 | fixed | shifted by the camera's motion, per `distanceFactor`/`dopplerFactor` and the profile's sound system | every game of the family sets the listener velocity and both factors |
