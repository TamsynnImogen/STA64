# PR #0000: The transport attack is an attack that boards

Evidence grade: read from the executables and the hooks, static, except where a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| transport attack order | Fo4 | a transport that boarded through raised shields, from where the ship stood | the ship closes in and fires, and beams parties over without firing once the shields are down and the target is in transporter range | the engine runs it as an attack |
| `ASSAULT` | Sta2Classic, Fo3, FleetOps4 | read, no effect: the capture command did nothing | the craft takes the capture command | the engine's order check |
| transport attack order for a craft without `ASSAULT` | Fo4 | taken from craft with `weldingAnimSpeed` 0 only | taken from any craft with the COMBAT type bit | the engine's order check there does not ask for `ASSAULT` |
| capture command in the palette | Fo4 | offered for craft with `weldingAnimSpeed` 0 | offered for craft with `ASSAULT` as well | the original offers it by that flag; the craft with `weldingAnimSpeed` 0 keep it until the running game is seen |
| plain attack of a craft with `ASSAULT` | Sta2Classic, Fo3, FleetOps4 | only fires | becomes a transport attack: a computer's always, a human's at medium or high special weapon autonomy | same |
| plain attack of a computer's craft with `ASSAULT` | Fo4 | only fires | becomes a transport attack, unless its special weapon autonomy is low | same |
| plain transport order that cannot start, craft with `weldingAnimSpeed` 0 | Fo4 | ended without effect | becomes a transport attack on a crewed enemy that can be commandeered | measured on a shielded target; the conditions are static |
| a transport ordered again, or after a stop | Sta2Classic, Fo3, FleetOps4, Fo4 | sent a party at once | the next party waits until it was due | the engine's timer runs on |
| target whose decommissioning has begun | Sta2Classic, Fo3, FleetOps4, Fo4 | could be transported to | nobody beams over | the engine's transport check |
| transport attack on an ally or an own ship | Fo4 | transported crew | refused | the command is for enemies |
