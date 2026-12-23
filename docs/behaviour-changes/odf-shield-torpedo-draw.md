# PR #2527: Drawn scales on the shield draw and the Fleet Operations torpedo sprite blend

Evidence grade: read from the executable, static (scale effects; the colony landing scale), read from the hooks, static (the torpedo sprite draw).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Colony landing scale | every profile that lands colony ships | the landing colony ship was drawn at its own size until it vanished | it is drawn smaller as it descends, by the same fraction that slows the descent | the engine sets that fraction as the ship's scale effect every update of the landing |
| Shield draw scale (caps, shields-down drawing, special bubbles) | all | followed the strategic view's growth only, uniformly | follows every scale effect STA64 draws (growth, wormhole transit stretch, colony landing shrink), multiplied per axis of the drawing; Roots `shieldScale` on top as before | the engine multiplies a shield drawing's own per-axis scale by the craft's scale-effect vector |
| `Sprite` on `unitorpedo` | Fo3, FleetOps4, Fo4 | a sprite of the table whose material is not additive left the shot as the class-coloured bolt | the sprite is drawn with its own blend (alpha blended or cut out), white, half size `Radius` | the hooks draw the sprite with its own material whatever its blend |
