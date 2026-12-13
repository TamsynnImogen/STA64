# PR #1907: the Fleet Operations cloak class follows each game

Evidence grade: read from the hook DLLs, static (Fleet Operations 3.x, 4.0 and Roots).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| cloak request short of special energy | Fo3, FleetOps4, Fo4 (`cloakingdeviceimp`, and a `cloakingdevicecontrol` or `initialCloak` start) | refused at once, like a stock device | kept pending; the cloak engages and pays when the pool holds `specialEnergyCost` | the hook's device leaves its trigger set when it cannot pay |
| engage after a decloak | Fo3, FleetOps4, Fo4 (`cloakingdeviceimp`) | allowed as soon as the disengage ended | requests are dropped until the device's `shotDelay` (times the crew reload factor, where crew slows reloads) has run out from the decloak | the hook restarts the device's shot timer on a decloak and drops triggers while it runs |
| `cloakingdevicecontrol` `initialCloak` | Fo3 | engaged the cloak when the control was switched on | ignored | the 3.x hook's control does not read the key; the later hooks do |
