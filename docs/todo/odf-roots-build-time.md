# Roots keys: game-setup build-time modifier (PR #2182)

## Needs your check

- [?] Fleet Operations profiles: the build-time factor is percent / 100 rounded once to single precision; the hook's Delphi arithmetic precision is inferred, not read. Bench: a ship at a non-default modifier finishes on the same tick in the original.

## Follow-ups

- [x] Set-up screens for the build-time modifier (#2421). Instant Action Advanced and the host lobby use the profile range, guests see the host value, and presets store `build_time_percent`.
- [ ] TrekPhysics: `trekPhysicsFile` as a second movement set chosen by a match option (stock Armada II always offered; Evolution and Roots when `GAME_OPTIONS_PHYSICS` is absent or 1; the 3.x hook has no control), with its protocol, save and digest seam. Left out of this PR.
- [x] Roots build boost: a producer carrying a speed-enhancer effect with a negative factor builds faster by its magnitude, and the speed-boost special skips the speed multiply for a negative `speedModifier` (today clamped to at least 1). #2113. (done in the build-time and station-placement PR: `Specials::build_boost`, applied to yard, evolver and rig builds; stations may switch the boost on)
- [ ] Armada I: `allows_station_motion` reads `ship`, which Armada I has no reader for; gate it off in Sta1Classic.
- [x] Computer-player build time: the AI build-time slider times `EASY_`/`MEDIUM_`/`HARD_AI_SPEED_HANDICAP` by difficulty for computer teams, on build and recycle time; only `HARD_AI_SPEED_HANDICAP` is parsed today, and none is applied. (the difficulty handicaps are applied in PR #2481; what remains, the match options and the other payouts, moved to `docs/todo/odf-ai-handicaps.md`)
- [ ] The exempt lookup name is compared with the lower-cased file name STA64 loads by; the engine compares case by case, so a mod file named in another case is scaled there and exempt here (interim).
- [ ] The A2FOExtensions build-tooltip module's seconds read the unscaled `build.ticks`; whether that module shows the scaled time is not read. (The station and yard reveal and the Roots tooltip modes take the scaled time since #2522.)
- [ ] Bench: whether the stock and each Fleet Operations shell offer the build-time slider in Instant Action or only in multiplayer.
- [ ] Native and Armada I keep a zero `buildTime` default (one tick): Native is STA64's own; Armada I's root default was not read.
