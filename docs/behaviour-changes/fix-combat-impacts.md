# PR #2926: Keep volley impacts separate and place explosions on the shield

Evidence grade: read from the executable, static, for the shield crossing and direction (#2601). The client estimates the last flight segment from the available shot samples.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Hull hit point | Stock shots | A volley could reuse its first hit point. | Each hit uses its own matched node or event fallback. | Separate projectiles can strike different points. |
| Shield explosion | Stock shots | Used the event point and the direction from the shooter. | Uses the incoming line at the shield when available. | A guided projectile can turn after launch. |
