# hitSound on every hit, beside the impact explosion's sound (#2537)

## Follow-ups

- [ ] hitSound, a hit with neither a hit sound nor a sounding impact explosion keeps STA64's generic shield or hull hit sound; whether the original plays anything there is not measured.
- [ ] Review nit: the `impact_cues` doc comment in `crates/sta64/src/audio/sfx.rs` grades the two-cue explosion rule "stock Armada II and Roots: measured"; only the hit sound part was measured on stock Armada II (it builds no impact explosion), the explosion part on Roots. The unit tests also set an impact explosion under the stock Armada II profile, which the reader never produces there.
