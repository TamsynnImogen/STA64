# Effect objects fire their area launchers (combat/effect-object-weapons)

## Follow-ups

- [x] `[FO3 FO4 Roots]` An effect object fires `cannonimp` with its own search, and in Roots its `special` weapons. (done: combat/effect-object-launchers; what is left is in that file)
- [ ] `[A2 FO3 FO4 Roots]` Whether a team's upgrades change the reload of an effect object's weapons is not established; STA64 leaves them out.
- [ ] `[FO3 FO4]` Ordnance on an effect object that STA64 does not know does nothing, not even count as a hit, and the weapon does not pay for it. Left after specials/effect-object-launch: in Fleet Operations 3.x and 4 the shield and energy emitters and the psionic disruptor.
- [ ] `[A2 FO3 FO4 Roots]` What the ball does with craft inside its `effectRadius` was not read, only that `damageValue` has no effect.
- [ ] The install-gated test of the cannons that find their own targets on effect objects: when a mod has no such weapon the test has nothing to compare. It must say so instead of passing or failing, and one content set that has the weapon must stay a required positive check.
