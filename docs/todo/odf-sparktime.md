# Damaged ship systems show their sparks as each game does (PR #1982)

## Needs your check

- [?] A damaged system sparks every half second at its own target hardpoints, in every profile: look at a ship with damaged engines in a mission (a few small white sparks at the engine nodes, at most four live per ship).

## Follow-ups

- [ ] Repair sparks: a script's `CraftCanRepair(false)` stops them in the original (the crew repair stops); the view does not carry the switch, so STA64 keeps drawing them (#1981).
- [ ] Repair sparks: at a yard or under a repair beam the original advances the spark timer by that repair's own step and sparks even under `CraftCanRepair(false)`; STA64 runs the timer on game time (#1981).
- [ ] Repair sparks: a destroyed system held off by a timed disable sparks in STA64; the original's timed disable stops it (the view does not tell destroyed-and-held from destroyed) (#1981).
- [x] Repair sparks: size from the selection radius, not the bounding sphere the original uses; shared with the hull-hit sparks' interim (#1981).
- [x] Repair sparks: once passive crew repair lands (the passive `<system>RepairTime` item), a damaged system's sparks end when the crew has repaired it, as in the original; no separate rule. (build-ready: No per-game rule beyond passive repair (see docs-odf-verdicts-d1-craft-core.md:7)) (done: sparks follow the damage, which passive repair now mends, odf/roots-system-keys)
