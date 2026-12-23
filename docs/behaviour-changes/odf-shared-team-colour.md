# PR #2545: Model ordnance and holo projections take the renderer's shared team colour

Evidence grade: read from the executable and the hooks, static (which objects count and the colour carried between frames: not measured, INTERIM).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `shotGeometry` model ordnance, `team*` face groups | Sta2Classic, Fo3, FleetOps4, Fo4, Native | Drawn white | Drawn in the renderer's one shared team colour: that of the oldest object the local player sees (pure green until any object is drawn); every model ordnance in a frame shares it and follows it when that object goes | The engine keeps one team colour that only the object draw writes; ordnance is drawn after the objects and writes none |
| Holographic projection's model, `team*` face groups | Sta2Classic, Fo3, FleetOps4, Fo4, Native | Drawn in the projected owner's seat colour | Drawn in the colour the object draw left just before it: the nearest newer object the player sees, or for the newest object the colour the last pass ended with | The object draw writes no colour for an object drawn as a projection, so it keeps the previous one (leftover colour: inferred) |
