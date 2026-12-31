# Armada II family: the plain missile class flies the torpedo flight

## Follow-ups

- [ ] Armada II family: the `myotron` ordnance class runs the same stock missile routine as the torpedoes (flight and shield contact; read from the executable, static), but STA64 fires it as an Armada II special shot (`specials::a2` shots: a flat pursuit at `shotSpeed` with no `lifeSpan`, seek phase, climb or shield contact). Give special shots of a flown class the torpedo flight: a flight record on the special shot (appended saved state), its launch and steps through `combat::flight`, the effect applied at the shield contact point, and shot rows for the drawing (size M).
- [ ] Armada I: whether the `missile` and `myotron` ordnance classes run the Armada I torpedo flight; STA64 keeps `missile` a plain homing shot there until a static check settles it.
- [ ] Stock Armada II: a `myotron` hit switches the engines off for the class's time and does no damage, whichever launcher fired it (read from the executable, static). From a launcher without `special` it is a plain damage projectile in STA64.
