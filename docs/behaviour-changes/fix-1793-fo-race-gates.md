# PR #1882: Filter Fleet Operations races by multiplayer map type

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `canPlayCaptureTheFlag`, `canPlayCollectLatinum`, `canPlayColonizePlanets` | Fo3, FleetOps4, Fo4 | Map conversion lost the type, so every race passed | Setup applies the existing race restrictions. Victory rules, goal text and Assault locks stay unchanged. | Shared game-type eligibility gate, static (#1793) |
