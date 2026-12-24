# Gate sound ties, the build exit radius and the computer's stasis cast (static reads)

## Follow-ups

- [ ] The original leaves enemies cloaked to the caster's team out of the threat, nearest and most-shields picks; check that STA64's assessed enemy list leaves them out too.
- [ ] `openSound`/`closeSound`: read Armada I's tie rule (STA64: lower id) and confirm the unseen-gate rule on stock Armada II, FO 3.x and FO 4, then regrade.
- [ ] `buildHardpoint`: Fleet Operations 3.x and Evolution stay `partial` until their build-exit routines are compared with stock (assumed the same).
- [x] `specials::a1::Reach::Any` and the `AItargetLocation` docs say "the computer's" cast, but every automatic cast takes it, a human team's craft included (the original's craft-level special fire runs for every craft, so the rule holds); reword "computer" to "automatic" in `a1.rs`, `automatic.rs`, `aitargetlocation.toml` and `rules/odf/combat.mdx`. (done in odf/aitarget-threat-peak)
