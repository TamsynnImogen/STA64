# hitSound on every hit, beside the impact explosion's sound (#2537)

## Follow-ups

- [ ] Armada II family: a hit plays only its ordnance's `hitSound`; an impact explosion brings its own `explSound`. With neither the hit is silent: the executable and the hooks have no general shield or hull hit sound (read from the executable, static). STA64 plays its own general one there. Drop it for these games, not for Armada I (part of #2376).
- [ ] Review nit: the `impact_cues` doc comment in `crates/sta64/src/audio/sfx.rs` grades the two-cue explosion rule "stock Armada II and Roots: measured"; only the hit sound part was measured on stock Armada II (it builds no impact explosion), the explosion part on Roots. The unit tests also set an impact explosion under the stock Armada II profile, which the reader never produces there.
