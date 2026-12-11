# PR #1721: smooth flight follow-ups, turn limits against the unit's own impulse speed

Evidence grade: read from the executable, static (the factor takes the craft's own impulse speed).

| key / rule | profiles | before (STA64, #1717) | after | why |
|---|---|---|---|---|
| turn limits while a temporary cap lowers the speed limit (attack approach, group pace, gravity slow, chant) | Sta2Classic, Fo3, FleetOps4, Fo4 | the speed over the capped limit, so a craft slowing to a cap turned with raised limits | the speed over the unit's own impulse speed: impulse-level limits while slowing | the cap is not the craft's impulse speed |
| replay format number | all | 22 | 23 (format 22 is refused) | the rule changes of #1717 do not move the Sta2Classic content digest, so old recordings would be accepted and diverge |
