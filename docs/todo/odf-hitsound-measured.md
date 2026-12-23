# hitSound on every hit, beside the impact explosion's sound (#2537)

## Needs your check

- [?] In a Roots battle, a photon torpedo hitting a hull with shields down plays its hit sound and its impact explosion's sound together; a phaser plays its hit sound when the beam ends, on shields and hull.

## Follow-ups

- [ ] hitSound, FO 3.x and FO4 Evolution: the rule measured on stock Armada II and Roots (every class, shields and hull, beside the impact explosion's own sound) is applied INTERIM; neither game has a bench descriptor yet. Continues the hitSound items of `odf-audio-keys.md`.
- [ ] hitSound, ordnance classes the bench did not cover (tractor beams, plain cannon and pulse classes): the measured rule is applied to them by inference.
- [ ] hitSound, a hit with neither a hit sound nor a sounding impact explosion keeps STA64's generic shield or hull hit sound; whether the original plays anything there is not measured.
- [ ] Impact audio, attenuation and sound variants against the original: not part of the 2026-12-23 bench (continues the `fix-2376-impact-audio.md` item).
- [ ] Review nit: the `impact_cues` doc comment in `crates/sta64/src/audio/sfx.rs` grades the two-cue explosion rule "stock Armada II and Roots: measured"; only the hit sound part was measured on stock Armada II (it builds no impact explosion), the explosion part on Roots. The unit tests also set an impact explosion under the stock Armada II profile, which the reader never produces there.
