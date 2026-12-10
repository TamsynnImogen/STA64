# Behaviour changes

STA64 follows the original engines bug-compatibly. This file records every
place where a PR removed or changed behaviour STA64 already had, so that
anyone who relied on the old behaviour can see what it was, what it is now and
why. Pure additions do not go here.

- One section per PR, newest first; one row per behaviour.
- A PR that removes or changes existing behaviour appends its section in the
  same PR and carries the same table in its PR body.
- Evidence grades are those of AGENTS.md: measured / read from data / read
  from the executable, static / not measured.
- Generic descriptors only: key names are fine; no stock names, values,
  addresses or counts (clean-room rules, "Research and game files").

## PR #1710: command palette flags and dest follow each game's rule

Evidence grade for every row: read from the executable, static (stock Armada
II, both Fleet Operations hooks, the Roots engine; one rule for the whole
Armada II family, only the data differs). Not measured in game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `transporter` | Sta2Classic, Fo3, FleetOps4, Fo4 | the sim refused a transport order from a unit with `transporter = 0` | the sim takes the order; the flag gates only the player's palette (stock HUD by the command's source, STA64 HUD by the flag) | the original's order path has no reader of the flag |
| `transporter` (sim gate) | Native | the sim refused a transport order from a unit with `transporter = 0` | the sim takes the order; the player's palette still hides the command for such a unit (STA64 HUD by the flag) | one sim rule for all profiles: the flag is a palette gate; a script or computer player order is no longer refused for it (STA64's AI issues none) |
| `transporter` absent (STA64 HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | an original ODF without the key could transport (any crewed unit) | the palette does not offer transport | the engine's default for the flag is off |
| `facility`, `has_crew` (recrew) | Sta2Classic, Fo3, FleetOps4, Fo4 | stations only; an absent key counted as on | any ship or station with both keys 1; absent is off | the engine makes the recrew helper only when both flags are set, on any ship or station |
| orders, formations and AI menu openers (stock HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | shown when a command inside the menu passed for the selection | orders: any selected unit has `ship` or `facility`; formations: the first selected unit has `ship`; AI: any selected unit has `alert` | the engine opens these menus by fixed rules, not by their contents |
| command key with a target (stock HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | always armed the pick, waiting for a click | gives the order at once when the object under the cursor has a flag the command's `dest` names (empty space counts as `spatial_object`); a command without a target goes out at once | the engine's execute check on a key press |
| unknown names in `source` / `sourceNot` | Sta2Classic, Fo3, FleetOps4, Fo4 | counted as a flag that is off (a `source` name made the command unavailable) | ignored | the engine drops names it does not know when it reads the lists |
| object with no flag at all | Sta2Classic, Fo3, FleetOps4, Fo4 | got every command with an empty source list | gets no command unless the command names a `sourceNot` | the engine's availability check |
| `show_sw_autonomy` default | Sta2Classic, Fo3, FleetOps4, Fo4 | on with any fraction of `maxSpecialEnergy` | on with at least one whole point | the engine reads the key as an integer |
| `alert` default | Sta2Classic, Fo3, FleetOps4, Fo4 | on for producer classes except one | on for every producer class | the producer constructor defaults it to on |

## PR #1709: ODF keys with no effect are ignored per game

Evidence grade for every row: read from the executable, static. Depends on
the added gate drain (`drainRate` on the wormhole generator, A2 family).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `TurnModifier`, `HitModifier` (chant) | all | the chant multiplied the unit's turn rate and divided the hit roll | no effect; fields removed | the chant class stores both and nothing reads them |
| `SpeedModifier` (chant) | Sta1Classic | the chant scaled impulse speed | no effect (A2 family unchanged) | Armada I's class stores it and never reads it |
| `facility`, `has_crew` | Sta1Classic | a value of 0 turned off a station's recrew (sim and LCARS button) | not read; recrew follows the class | Armada I reads no command-palette flag |
| `timeAtMaxSize` (black hole, flux wave) | Sta2Classic, Fo3, FleetOps4, Fo4 | the ODF value set the full-size hold | the engine default hold | the original looks the key up under a name no ODF line matches |
| `scaleCount` (utritium beam) | A2 family | the ODF count sized the field | the engine's own constructor count | the class stores it and never uses it |
| `extractionInterval` (resource extraction beam) | A2 family | drained in pulses of the ODF interval | drains every tick: same total, a spark every tick | no game reads the key |
| `lifetime` (wormhole generator) | A2 family | the gate closed after the ODF time | no time limit: closes when switched off or when `drainRate` cannot be paid | the original counts the timer down but never tests it |

## PR #1708: hardpoint target keys follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I,
stock Armada II, both Fleet Operations hook builds). The Roots engine's own
routines were not compared yet.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `hullTargetHardpoints`, `criticalTargetHardpoints` (beam aim) | Sta1Classic | beams rolled to hull or critical aimed at those key nodes | the beam ends at the target root; the keys no longer count toward the beam-target gate or the beam digest | Armada I does not read the keys |
| `criticalTargetHardpoints` (mine aim) | Sta2Classic | a mine steered to the critical key's node | a mine rolls a hit location and steers to that location's node nearest the target centre; crew and hull locations go to the root | stock Armada II does not read the key |
| `hullTargetHardpoints` (drawn beam end) | Sta2Classic (interim) | the end was a node of the hull key chosen by the shot hash | the node of the rolled location's list nearest the muzzle (the display location is rolled from the shot hash over the target's hit weights) | stock Armada II does not read the key; the roll at fire time is still TODO |
| extra and assimilated weapons (firing node) | Sta2Classic | fired from the unit centre | fire from the first weapon slot's node | the original uses the first slot's node when no extra-weapon list applies |
| `extraWeaponHardpoints` | Sta1Classic, Sta2Classic | n/a (not parsed) | not read, ignored on purpose | neither game reads it |

## PR #1707: stock Armada II rules on for the Fleet Operations profiles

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
