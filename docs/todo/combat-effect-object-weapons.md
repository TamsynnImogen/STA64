# Effect objects fire their area launchers (combat/effect-object-weapons)

## Needs your check

- [?] Stock Armada II: an ultritium burst hurts every side but its owner's around it, once per `shotDelay` of its ball's weapon, and stops with the ball.

## Follow-ups

- [x] `[FO3 FO4 Roots]` An effect object fires `cannonimp` with its own search, and in Roots its `special` weapons (#2568). (done: combat/effect-object-launchers; what is left is in that file)
- [ ] `[A2 FO3 FO4 Roots]` Whether a team's upgrades change the reload of an effect object's weapons is not established; STA64 leaves them out (#2568).
- [ ] `[FO3 FO4]` Ordnance on an effect object that STA64 does not know does nothing, not even count as a hit, and the weapon does not pay for it (#2573). Left after specials/effect-object-launch: in Fleet Operations 3.x and 4 the shield and energy emitters and the psionic disruptor.
- [ ] `[A2 FO3 FO4 Roots]` What the ball does with craft inside its `effectRadius` was not read, only that `damageValue` has no effect.
