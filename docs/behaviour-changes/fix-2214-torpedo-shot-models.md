# PR #2236: Render: Fleet Operations torpedoes draw their shotGeometry model

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `unitorpedo` shot drawing, Stock look (`shotGeometry`, `Sprite`) | Fo3, FleetOps4, Fo4 | Every shot of the class drawn as one class-coloured bolt, whatever its `shotGeometry`, `Sprite` or `lightColor` | Its `Sprite` when the sprite table has it (white, half size `Radius`); else its `shotGeometry` model at native size, front along its flight, with its sprite and emitter nodes; nothing when it has neither (read from the hooks, static) | The hooks draw the class this way; distinct torpedoes now look distinct (#2214) |
| `unitorpedo` shot light (`lightColor`), Stock look | Fo3, FleetOps4, Fo4 | No point light | Its `lightColor` point light at the shot while it flies (engine rule for every ordnance class, read from the executable, static) | The class is now drawn by the stock shots, which carry the light |
