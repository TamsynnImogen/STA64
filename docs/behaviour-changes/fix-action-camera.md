# PR #0000: The cinematic window shows more events and frames them as Armada II does

Evidence grade: read from the executable, static; not measured in a running game. Armada I and STA64's own content are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A cut to another scene | Sta2Classic, Fo3, FleetOps4, Fo4 | Went straight to the scene's strongest event. | Opens with a wide shot of everything in the scene, then shows its events. The wide shot is much longer in Fleet Operations 3. | The original's order. |
| Where the camera stands | the same | On the line between the two ships. | To the side of that line and behind the ship it follows; the line stays the same for a whole scene. What the camera follows and what it looks at depends on the event. | The original's framing. |
| From above, level or below | the same | By the share of the shot's own entities on the first one's team. | From below when the scene holds more entities of other players than of the first one's owner, or when nobody owns it; level for torpedoes and explosions; else from above. | The original's rule. |
| A beam's shot | the same | A medium shot of the shooter for a fixed time. | A very wide shot of both ends, for the ordnance's `lifeSpan`. Tractor beams and their kin: the same picture for a fixed time. | The original's rule. |
| Weapon key `special` | the same | Not looked at here. | A special weapon's shot outranks every other event. | The original's rule. |
| Fire at no target | the same | A weak shot for a few seconds. | A stronger, shorter one. | The original's rule. |
| A yard, research station or other producer that builds | the same | One shot at the start, as for a construction ship. | A shot at the start and after every two seconds of the build. | The original's rule. |
| A dying ship | the same | One shot when it explodes. | A shot for as long as it dies, then one of the explosion, from further away when it starts a shockwave. Units removed without an explosion give none. | The original's rule. |
| Far plane of the window's camera | the same | The map camera's. | The window's own, much nearer one. `CINEMATIC_FAR_CLIPPING_PLANE` in `ART_CFG.h` has no effect, `CINEMATIC_NEAR_CLIPPING_PLANE` has. | The original's rule. |

New events that give a shot: a wormhole that opens or closes, a freighter or a damaged ship that takes or leaves its dock, a construction that is cancelled.
