# transferStats carries timed effects and Roots colony state (PR #2473)

## Needs your check

- [x] transferStats: read from the hooks (static): the reveal is copied with its time under `transferStats`; the cloak state is copied whenever both units have a device, whatever `transferStats` says; a ram, extra cooldowns and resource-weapon state are not effects on the source and are not carried. STA64 follows since the `odf/transferstats-replace` PR.
- [x] transferStats in Roots: there is no planet block; the extra block copies a shipyard's rally point (read from the hooks, static). STA64 dropped the population copy and copies the rally instead since the `odf/transferstats-replace` PR.

## Follow-ups

- [ ] transferStats: the weapon-slot status arrays between matching weapon counts (#2300), still the separate preserved-status path.
- [x] transferStats: effects the source cast on other objects are neither re-homed nor ended; they run their time on their targets, naming the old caster (read from the hooks, static). STA64 does the same; tested in `an_effect_the_source_cast_on_another_unit_runs_on`.
