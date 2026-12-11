# PR #1707: stock Armada II rules on for the Fleet Operations profiles

Evidence grade for every row: read from the executable and the hook, static.
Before: the rule was off in the profile. After: the stock Armada II rule runs.
`Fo3` is the 3.x line, `Fo4` is the Roots engine.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `weapon_hit_roll` | Fo3, FleetOps4 | off | stock rule | the engine leaves the routine unchanged |
| `weapon_target_damage` | Fo3, FleetOps4, Fo4 | off | stock rule (Roots' extra multiplier not implemented yet) | routine unchanged |
| `weapon_target_masks` | Fo3, FleetOps4, Fo4 | off | stock rule (the hook's extra target gate not implemented yet) | routine unchanged |
| `dying_phase` | Fo3, FleetOps4 | off | stock rule | routine unchanged; Fo4 stays off because Roots changes the death timer |
| `beam_damage_at_end` | Fo3, FleetOps4, Fo4 | off | stock rule, for the regular beam class (FO's own beam class not implemented yet) | routine unchanged |
| `ordnance_flight` | Fo3, FleetOps4, Fo4 | off | stock rule, for the stock torpedo classes (FO's own torpedo class not implemented yet) | routine unchanged |
| `warp_shape` | Fo3, FleetOps4, Fo4 | off | stock rule | routine unchanged |
| `warp_gates` | Fo3 | off | stock rule (FleetOps4, Fo4 unchanged) | routine unchanged |
| `warp_routing` | Fo3, FleetOps4, Fo4 | off | stock rule; zero dewarp multipliers in their own content find no fields | routine unchanged |
| `shield_zero_hold` | Fo3, FleetOps4, Fo4 | off | stock rule | routine unchanged |
| `engines_off_drift` | Fo3, FleetOps4, Fo4 | off | stock rule | routine unchanged |
| profile-name gates inside the stock routines | hero dying phase and its digest entry: Fo3, FleetOps4 (was Sta1Classic, Sta2Classic); 3D beam break distance and stock torpedo flight (default life, 3D launch and flight, drop of a target that turns hidden): Fo3, FleetOps4, Fo4 (was Sta1Classic, Sta2Classic); beam cancel by hiding nebula or planet: Fo3, FleetOps4, Fo4 (was Sta2Classic) | stock profiles only | every profile whose engine keeps the stock routine | the gates were narrower than the engines' difference |

Still off, not implemented yet: `weapon_hit_roll` and `dying_phase` in Fo4,
`weapon_cloak_fire` in all three, `pd_energy` in Fo3. `crew_weapon_delay` stays off everywhere (not measured).
