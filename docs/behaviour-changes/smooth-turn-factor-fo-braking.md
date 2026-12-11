# PR #1717: smooth flight, at-rest turn fractions and Fleet Operations braking

Evidence grade for every row: read from the executable, static (stock Armada II; the
Fleet Operations engines are the same routine; the braking row from the three FO hooks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `turnOmegaFractionAtRest`, `turnAlphaFractionAtRest` | Sta2Classic, Fo3, FleetOps4, Fo4 | turn rate and acceleration scaled by `f + (1 - f) s`, `s` the share of impulse speed clamped to 0..1: a craft with a low fraction turned slowly or not at all from rest | scaled by `f + (1 - f) max(1, s)`: no effect at or below impulse speed, at rest included; above impulse (at warp) the rates rise | the original's factor never goes below 1 |
| turn limits at warp | Sta2Classic, Fo3, FleetOps4, Fo4 | a craft at warp turned with its impulse-speed limits | the limits see the warp speed, so the fractions raise them | the original computes the factor from the craft's actual speed |
| leftover turn with no turn acceleration at rest (#1038, #1310) | Sta2Classic, Fo3, FleetOps4, Fo4 | a craft with no turn acceleration at its speed braked a leftover turn at its full-speed turn acceleration and could not start a turn | removed: the turn acceleration no longer drops at rest, so the normal controller runs and a leftover turn is braked at the turn acceleration | the interim rule existed only because of the wrong factor |
| held craft (a script's speed 0) | Sta2Classic, Fo3, FleetOps4, Fo4 | turned at its at-rest rate | turns at its impulse-speed limits | follows from the factor |
| `backwardAccel` | Fo3, FleetOps4, Fo4 | ignored; braking to a stop at the forward acceleration | braking to a stop (no target, arrival, facing a target, nothing left ahead of the craft) at `backwardAccel` times the forward acceleration (`brake_accel` switch) | the FO hooks patch the controller so; stock Armada II still ignores the key |
