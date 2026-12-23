# Roots fillers: tests and the transwarp front

- [ ] Roots engagement range: the parsed-ODF test reads the range-skip `buttonSlot` in `sta_content`; a sim test that goes from a parsed ODF to `attack_range` needs a seam that builds a profile-aware weapon from text (not added here).
- [x] Transwarp drive (#2333): the caster's move order goes `initialDistance` ahead along its 3D front, not the flat heading (A2 family). Not built here: `initialDistance` is open under #2333 and left to its owner. (done: `odf/toggle-transwarp-3d`: the move order goes along the caster's pitched nose, `sta_sim::specials::a2`)
- [ ] Clean-room: `stock_shots_tests.rs` still uses three model names that follow the stock naming pattern and a few sprite names that may be stock; rename them to invented names where the render code does not match on them (class labels stay: modders write them).
