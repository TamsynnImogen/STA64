# PR #1795: Every explosion plays its explSound; stock gate pairs sound once

Part of #1791. Audio is presentation: no simulation, replay or save format changes (the gate fix drops an event
for one end of a pair; the event stream is not hashed).

Evidence grade for every row: read from the executable, static (the Fleet Operations rows derived from the stock routines).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shockwave ring `explSound` | all | silent | the ring plays its `explSound` once at the explosion after `shockwaveDelay`, for craft above `shockwaveMinimum`, under every look (INTERIM: the definition's radius and real-time delay) | every explosion class plays it on its first simulate |
| self-destruct sound | all | the unit's fireball sound | the `selfDestruct` explosion object's own `explSound` (silent when it names none); a plain death keeps the fireball's | the spawned object plays its own sound |
| `openSound` / `closeSound` of a gate pair | Sta2Classic | both ends sounded | one sound per open or close, from the first end in id order (INTERIM: the original sounds the end whose own update switched the pair, which can be the other one) | the partner is switched by writing its state, so one sound per pair |
