# PR #1727: Borg flight model follows the Armada II engine

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet
Operations engines and hooks leave the routines unchanged). The control frame rate is STA64's
existing assumption (not measured).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `physics = "borg"` units | Sta2Classic, Fo3, FleetOps4, Fo4 | flew the smooth model with its default keys (turn, then go, nose first) | fly the Borg control: velocity servo in any direction, the nearest side leads, Borg spin law; the smooth turn and braking limits do not apply to them | the engine gives them the Borg control |
| Borg warp entry | Sta2Classic, Fo3, FleetOps4, Fo4 | nose within the smooth cone of the goal and above 0.9 of impulse speed | facing within ten degrees of the facing it wants, at any speed; warp travel along the velocity | the Borg control's warp check |
| Borg drift and warp travel | Sta2Classic, Fo3, FleetOps4, Fo4 | along the nose | entering warp and at warp: toward the goal; leaving warp and adrift: along the velocity; adrift, the facing wanted becomes the current one | the Borg control moves by the velocity it asks for; its drift resets the facing wanted |
| Borg attacker in range | Sta2Classic, Fo3, FleetOps4, Fo4 | brakes and turns its nose to the target | brakes; no turn to face | the Borg control has no facing servo |
