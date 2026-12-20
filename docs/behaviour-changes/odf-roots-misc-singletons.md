# PR #2246: ODF one-off keys per game (rollRate, particleArt, initialDistance, offSound, m_maxResource, techFile#)

Evidence grade for every row: read from the executables, static (the Fleet Operations engines run the stock routines; the Roots engine leaves them unchanged; the Fleet Operations hooks add no reader).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `rollRate` (nanite shot with a target) | every profile | the roll sped up over the flight | a steady spin of `rollRate` radians a second; only a shot without a target speeds up | the shot's orientation is rebuilt from its lead direction every update while it has a target |
| computer override `particleArt` end | Sta2Classic, Fo3, FleetOps4, Fo4 | the model left the target after `targetSystemDuration` | the model stays on the target until the takeover ends; `targetSystemDuration` is not read | nothing clears the model from the takeover's effect; the key only times the hidden ordnance's expiry |
| transwarp drive `initialDistance` | Sta2Classic, Fo3, FleetOps4, Fo4 | the caster stopped at launch | the caster is ordered `initialDistance` ahead of its nose until the jump stops it (none set: a stop, as before) | the drive's launch orders its owner to the drive's place |
| fusing weapon `offSound` | Sta2Classic, Fo3, FleetOps4, Fo4 | not played | played once at the fused ship when the fusion completes | the fusion plays its weapon's off sound on the new ship |
