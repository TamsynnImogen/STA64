# PR #2197: Nebulae tumble at a fixed pace of play; black hole creators and flux waves shed their light

Evidence grade: read from the executables, static (every game; the Fleet Operations engines and Roots run the same routines), unless the row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| nebula tumble and pulse pace (`min_speed_change`, `speed_change_period_divisor`, `speed_change_range`) | every profile (Stock look) | 60 steps per second of game time: faster at a higher game speed | 60 steps per second of time played: the same at any game speed, none while paused and none on frames with no sim running (a map shown before its sim is linked) | the original steps once per drawn frame; the game speed scales only each frame's time step |
| `lightColor` on a black hole creator or flux wave | every profile with the class (Stock look) | no light | the ordnance light at the model's place while the model is drawn | both are ordnance classes, and every shown ordnance registers its light |
