# PR #2438: Size and centre the Armada II family transport glow by the engine's model sphere

Evidence grade: read from the Armada II executable, static (FO3, FO4 and Roots derived).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `transportSprite` | Sta2Classic, Fo3, FleetOps4, Fo4 | The transport glow's half size was the mesh-only `database_radius` times `scaleSOD`, centred on the drawn body. | The transport glow's half size is the model's bounding sphere radius over mesh vertices, sprite node quad corners (billboard and oriented) and cloud emitter boxes after `scaleSOD`, and its centre is the object's world position plus that sphere's centre, unrotated. | Matches the Armada II executable's hierarchy bounding volume and transport glow placement (read from the Armada II executable, static; FO3, FO4 and Roots derived; #2335). |
