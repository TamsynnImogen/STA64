# Gate sound ties, the build exit radius and the computer's stasis cast (static reads)

## Follow-ups

- [ ] `openSound`/`closeSound`: read Armada I's tie rule (STA64: lower id) and confirm the unseen-gate rule on stock Armada II, FO 3.x and FO 4, then regrade.
- [x] `specials::a1::Reach::Any` and the `AItargetLocation` docs say "the computer's" cast, but every automatic cast takes it, a human team's craft included (the original's craft-level special fire runs for every craft, so the rule holds); reword "computer" to "automatic" in `a1.rs`, `automatic.rs`, `aitargetlocation.toml` and `rules/odf/combat.mdx`. (done in odf/aitarget-threat-peak)
