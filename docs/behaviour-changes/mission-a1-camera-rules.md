# PR #0000: Armada I mission camera, fade and fleet-wide order calls follow the original

Evidence grade for every row: read from the executable, static (Armada I and stock Armada II; Fleet
Operations and the Roots mission DLL host run the Armada II calls). Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A1 `FadeIn` / `FadeOut` third argument | Sta1Classic | ignored, always black | non-zero fades to white, 0 to black | the engine picks one of two colours by it |
| A1 `FadeOut` start | Sta1Classic | ran on from the screen's current level | the screen clears at once, then fades out | the call resets the fade level to clear |
| A1 `FadeIn` with a delay | Sta1Classic | the screen stayed as it was until the delay ended | the screen is covered at once and stays covered through the delay | the call sets the fade level to covered before its delay runs |
| A1 `StopAllShips` bools | Sta1Classic | ignored: every live owned unit stopped | the first keeps special-forces craft only, the second leaves out `is_starbase` classes; derelicts never | it is `CommandAllShips(STOP, ...)` |
| A1 `CommandAllShips` last flag | Sta1Classic | left out every station class | leaves out classes whose ODF sets `is_starbase` | the engine reads the class's starbase key |
| A1 `InQueue` on a handle that names nothing live | Sta1Classic | raised an error | answers false | the engine answers false |
| A1 `CineractiveShot` object eye with a path target, and the two `bool` target forms | Sta1Classic | raised (no overload) | taken by the shot model | the engine has all twelve forms |
| `CineractiveTargetOffset`, `CineractiveShotTrackLeft` (A1, A2), `SetPathSegmentSpeedModifier` (A2) | every profile | not bound: a call raised | bound; outside a cineractive they do nothing | the original crashes there; STA64 ignores them, as every shot call |
