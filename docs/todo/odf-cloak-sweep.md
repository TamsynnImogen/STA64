# Cloak keys from the per-game sweep (PR #2131)

## Follow-ups

- [x] Cloak enhancer and a toggled point defence: the order to switch it on from a full cloak passes through the enhancer (done: `Specials::cloak_gate_open_to_orders`; test `a_cloak_aura_lets_a_cloaked_ally_switch_its_point_defence_on`, combat/cloak-no-wait).
- [ ] Disengaging craft as targets: a craft that is disengaging is not a valid target for a shooter whose own sensors do not see cloaked craft (`later-cloaking-core-1724-2026-12-11-read-from-the-executable.md` decloaking-targets item). Needs a decloaking unit flag in the view; `UnitFlags` has no free bit while formats are frozen.
- [ ] Immediate cloak and the completion bands: render side, not started here.
- [x] Enhanced-cloak white wave light: the view now lists the craft (`WorldView.a1_specials.cloak_enhanced`); draw it in `render/stock/wave_lights.rs` (`odf-render-rumble-cloak.md`). (done in special-lights)
- [ ] Shields-down bands under a stock cloak's shield hold (`odf-roots-system-keys.md`): hide them while the craft has a cloak row in the Armada II family (render side).
- [ ] Armada I and Native: weapons that were off when the cloak engaged and come back on under it (a repair, a script) are not held again, as they are in the Armada II family (`Specials::step`). An ordinary weapon does not ask `cloakEnable` there either (read from the executable, static). Paused with the rest of Armada I.
- [ ] Armada I nebula `disableCloak` on an engaging cloak: STA64 keeps stopping the engage at once (`Specials::force_decloak`); the Armada I nebula call is not traced (its plain decloak acts only on a full cloak, as stock Armada II's). Trace it when Armada I resumes.
