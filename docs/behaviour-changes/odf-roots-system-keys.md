# PR #2122: Roots system, hit-location and repair keys follow each game

Evidence grade for every row: read from the executable, static (stock Armada II; Fleet
Operations 3.x, 4.0 and Roots run the same routines unchanged), except the passive hull
regeneration, also measured on stock Armada II.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `healthRate`: passive hull regeneration | Sta2Classic, Fo3, FleetOps4, Fo4 | hulls regenerated only at yards and under repair beams | every live ship and station that is not exploding, not derelict and allowed to repair regains `healthRate` a second up to its maximum (absent: a fixed share of its own `shieldRate`), with no combat gate | the craft update regenerates the hull every tick |
| destroyed or switched-off shield generator | Sta2Classic, Fo3, FleetOps4, Fo4 | the shields were held at zero every tick while the generator was off | the shields left keep absorbing; only their regeneration stops | the generator only gates regeneration |
| `shieldGeneratorHitPoints` zero or less | Sta2Classic, Fo3, FleetOps4, Fo4 | no generator, shields regenerated as usual | the generator is never online, so the shields never regenerate | a system with no hit points never comes online |
| `<system>HitPoints` absent | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 (ships and stations) | no such system | a minimal present system (the engine's root default) | the reader keeps the root default |
| `<system>HitPoints` with a fraction | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 (Native keeps the fraction) | the fraction was kept | cut to a whole number | the engines read an integer |
| `SYSTEM_HITPOINTS_BONUS` | Sta2Classic, Fo3, FleetOps4, Fo4; Sta1Classic with `USE_SYSTEM_HITPOINTS` on | ignored | added to every system with hit points | the reader adds it |
| `hullHitPercent` absent | Sta2Classic, Fo3, FleetOps4, Fo4 | the hull took what the other weights left of 100 | the hull takes a full share and all weights are scaled to the whole roll | the weight rebuild |
| crew weight | Sta2Classic, Fo3, FleetOps4, Fo4 | scaled weight kept its fraction; a derelict's crew weighed nothing | cut to a whole number after scaling; a derelict's crew keeps its weight (a hit there does nothing) | the weight rebuild |
| hit-location roll | Sta2Classic, Fo3, FleetOps4, Fo4 | a uniform value with two decimals | a whole-number percentile | the roll |
| facing blend with a system out of action | Sta2Classic, Fo3, FleetOps4, Fo4 | percentages rescaled first; only the dead system's facing part was spread | no rescale; the system's whole blended weight goes in equal parts to the hull, the working systems and the crew (when aboard); a unit with no crew aboard hands the crew's weight on too | the blend's redistribution |
| `<system>RepairTime`: passive system repair | Sta2Classic, Fo3, FleetOps4, Fo4 | systems mended only at yards and under repair beams | every live, non-derelict craft allowed to repair mends each damaged system a point per modified time; script-switched-off and timed-off systems wait | passive crew repair |
| destroyed system switch-on | Sta2Classic, Fo3, FleetOps4, Fo4 | back on with its first mended point | a system a hit destroyed comes back on only when whole (yards, repair ships and passive repair) | re-enable at full hit points |
| `<system>RepairTime` absent | Sta2Classic, Fo3, FleetOps4, Fo4 (Sta1Classic yards and repair ships stay instant) | instant repair at yards and repair ships | the built-in second a point (times the race factors) | engine default |
| repair time beyond the fixed-point range | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | instant repair | the slowest repair | STA64 range rule |
| stock cloak shields | Sta2Classic, Fo3, FleetOps4; Fo4 with a nonzero `unsafeCloakDistance` | shields stayed up and regenerating | held at zero from the engage to the end of the decloak, back in one step at the recorded value after the generator's off-time plus `shieldDelay` | the stock cloak's shield drop |
| a script's damage destroys the shield generator but leaves it switched on | Sta2Classic, Fo3, FleetOps4, Fo4 | the shields kept regenerating | no regeneration until a point is mended; the shields left keep absorbing | a destroyed generator does not regenerate |
| a script's repair of a system a hit destroyed | Sta2Classic, Fo3, FleetOps4, Fo4 | points taken off, the system stayed off | the system comes back on once whole, as any repair | re-enable at full hit points |
