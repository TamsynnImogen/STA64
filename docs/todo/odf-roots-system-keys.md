# Roots system, hit-location and repair keys follow each game (part of #883)

## Needs your check

- [?] With the facing blend, STA64 starts from the authored percentages (an absent `hullHitPercent` a full share); whether the blend reads the authored or the rebuilt weights is not traced.
- [ ] Armada II family: a script that switches the shield generator off only takes the system offline; the shields keep their points (read from the executable, static). STA64 empties them (`edit_subsystem_switch`).

- [ ] Armada II family: while a script's permanent disable is set, a system neither mends, by itself or in a yard, nor comes back. A plain script switch-off does not stop the mending, and the system comes on again when it is whole (read from the executable, static). STA64 mends under the permanent disable too.
- [?] Armada I with `<system>RepairTime` absent: STA64 keeps yards and repair ships instant and passive repair at one second a point. Bench a damaged and a destroyed system without the key at a yard, under a repair beam and left alone.

## Follow-ups

- [x] `repair/service.rs` keeps its own copy of the default `healthRate` share; use `combat::damage`'s constant there once #2116 is merged (not touched here to stay out of its functions). (done: `service.rs` reads `DEFAULT_HEALTH_RATE_SHARE`, odf/roots-system-keys)
- [x] Modified repair time: the Armada II family divides it by the repair factor of the craft's timed hyper effect, not by a team repair upgrade (no upgrade or research term enters the formula). (done: passive repair passes the divisor like yards and repair ships, odf/roots-repair-times)
