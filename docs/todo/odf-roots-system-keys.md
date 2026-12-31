# Roots system, hit-location and repair keys follow each game (part of #883)

## Needs your check

- [?] The Armada II family weighs a system under a timed switch-off that still has hit points; STA64 also gives no weight to a system a script switched off (or a derelict's switched-off systems). Whether the engine's weight rebuild drops those too is not traced.
- [?] With the facing blend, STA64 starts from the authored percentages (an absent `hullHitPercent` a full share); whether the blend reads the authored or the rebuilt weights is not traced.
- [?] A script switching off the shield generator zeroes the shields in every profile (`edit_subsystem_switch`); in the Armada II family a switched-off generator otherwise leaves them absorbing. Whether the script disable zeroes them is not traced.

- [?] Armada II family passive repair: a system destroyed by a hit and also switched off by a script mends and comes back on in STA64 (the latch wins); whether the script disable holds it in the original is not traced.
- [?] Armada I with `<system>RepairTime` absent: STA64 keeps yards and repair ships instant and passive repair at one second a point. Bench a damaged and a destroyed system without the key at a yard, under a repair beam and left alone.

## Follow-ups

- [x] `repair/service.rs` keeps its own copy of the default `healthRate` share; use `combat::damage`'s constant there once #2116 is merged (not touched here to stay out of its functions). (done: `service.rs` reads `DEFAULT_HEALTH_RATE_SHARE`, odf/roots-system-keys)
- [x] Modified repair time: the Armada II family divides it by the repair factor of the craft's timed hyper effect, not by a team repair upgrade (no upgrade or research term enters the formula). (done: passive repair passes the divisor like yards and repair ships, odf/roots-repair-times)
