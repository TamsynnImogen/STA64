# Roots keys: game-setup build-time modifier (PR #2182)

## Needs your check

- [?] Fleet Operations profiles: the build-time factor is percent / 100 rounded once to single precision; the hook's Delphi arithmetic precision is inferred, not read. Bench: a ship at a non-default modifier finishes on the same tick in the original.

## Follow-ups

- [x] Set-up screens for the build-time modifier (#2421). Instant Action Advanced and the host lobby use the profile range, guests see the host value, and presets store `build_time_percent`.
- [x] Roots build boost: a producer carrying a speed-enhancer effect with a negative factor builds faster by its magnitude, and the speed-boost special skips the speed multiply for a negative `speedModifier` (today clamped to at least 1). #2113. (done in the build-time and station-placement PR: `Specials::build_boost`, applied to yard, evolver and rig builds; stations may switch the boost on)
- [x] Computer-player build time: the AI build-time slider times `EASY_`/`MEDIUM_`/`HARD_AI_SPEED_HANDICAP` by difficulty for computer teams, on build and recycle time; only `HARD_AI_SPEED_HANDICAP` is parsed today, and none is applied. (the difficulty handicaps are applied in PR #2481; what remains, the match options and the other payouts, moved to `docs/todo/odf-ai-handicaps.md`)
- [ ] Armada I: read the root default of an absent `buildTime`; STA64 uses one tick there.
