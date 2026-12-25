# Effect objects fire their area launchers (combat/effect-object-weapons)

## Needs your check

- [?] Stock Armada II: an ultritium burst hurts every side but its owner's around it, once per `shotDelay` of its ball's weapon, and stops with the ball.

## Follow-ups

- [ ] `[A2 FO3 FO4 Roots]` An effect object fires only its area launchers: `cannonimp` with its own search, `cannon` and `launcher` with `targetLocation`, `toggleweapon` and `regeneration` are missing, and in Roots its `special` weapons (#2568).
- [ ] `[A2 FO3 FO4 Roots]` `a2_switch_off_dropped` asks a weapon's `class` for `toggleweapon`, `areacannon` or `areamissile`, but with an ordnance that field holds the ordnance's class: ask `launcher` instead and test it with an ordnance.
- [ ] `[A2 FO3 FO4 Roots]` Whether a team's upgrades change the reload of an effect object's weapons is not established; STA64 leaves them out (#2568).
- [ ] `[A2 FO3 FO4 Roots]` Ordnance on an effect object that STA64 does not know does nothing, not even count as a hit (#2573).
- [ ] `[A2 FO3 FO4 Roots]` What the ball does with craft inside its `effectRadius` was not read, only that `damageValue` has no effect.
