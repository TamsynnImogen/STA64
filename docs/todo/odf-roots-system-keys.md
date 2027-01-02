# Roots system, hit-location and repair keys follow each game (part of #883)

## Needs your check

- [?] Armada I with `<system>RepairTime` absent: STA64 keeps yards and repair ships instant and passive repair at one second a point. Bench a damaged and a destroyed system without the key at a yard, under a repair beam and left alone.

## Follow-ups

- [x] `repair/service.rs` keeps its own copy of the default `healthRate` share; use `combat::damage`'s constant there once #2116 is merged (not touched here to stay out of its functions). (done: `service.rs` reads `DEFAULT_HEALTH_RATE_SHARE`, odf/roots-system-keys)
- [x] Modified repair time: the Armada II family divides it by the repair factor of the craft's timed hyper effect, not by a team repair upgrade (no upgrade or research term enters the formula). (done: passive repair passes the divisor like yards and repair ships, odf/roots-repair-times)
