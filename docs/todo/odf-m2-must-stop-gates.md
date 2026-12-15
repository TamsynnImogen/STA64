# Keys a game ignores no longer act in that profile (sweep M2 must-stops), PR #1987

## Follow-ups

- [ ] A weapon of the replacement class in Armada I or stock Armada II now loads as an ordinary weapon (no replacement rule, not a special). What those engines do with a class label they lack is not traced; check that it neither fires nor shows a button.
- [ ] The map-start swap of resource markers (`crates/sta_content/src/map.rs`, `moon_variants`) reads the replacement class's first group in every profile; check per game whether Armada I and stock Armada II do the swap at all.
- [x] `speedModifier` on hover craft: STA64 has no hover control yet (hover craft fly smooth, interim), so the factor scales the interim smooth impulse rather than the hover control's own speed term. (accepted: Interim until hover control exists; tied to hover item)
- [x] The chant's hover-only speed factor (`crates/sta_sim/src/kinematics.rs`, `chant_speed`) has no test of its own since review moved the speed boost out of that gate: add one that fails without the gate (a smooth chanting craft keeps its impulse in the Armada II family, a hover one and any Native craft go faster).
