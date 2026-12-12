# PR #1807: Keep stock loading visible through the completed bar hold

Evidence grade: reproduced and measured in STA64 with an authored Fleet Operations mount and a controlled frame clock.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stock loading and `LOAD_DELAY` during offline deployment | Fo3, FleetOps4, Fo4 with the stock look and a mounted loading screen | Deployment replaced the stock screen on entry to Loading and could advance before the timed hold. | The picture, tip and bar stay through the load and completed hold. The deployment briefing follows. | The handoff keeps the mounted screen visible for its full authored delay. |
