# PR #3043: Cloak detectors show the cloaked ships they mark

Evidence grade: read from the hooks, static (the same class in all three builds); which ships detect is read from data.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| ordnance `classLabel = "cloakdetector"` | Fo3, FleetOps4, Fo4 (Armada I and II have no such class, unchanged) | Flew as a projectile without a speed, never arrived, and marked nothing. Each one stayed in the match until its target was gone | Marks its target in the tick of the shot, for `specialValue` seconds. It does not fly, hits nothing and draws no hit location | The hooks' ordnance attaches its effect to the target in its first update and ends |
| who sees a marked ship under full cloak | Fo3, FleetOps4, Fo4 | Would have been every team with sensors on it (no mark was ever made) | The team that fired and its confirmed allies, where that team's own sensors reach | The hooks add those teams to the ship's sight mask, for a place in the detecting team's fog |
