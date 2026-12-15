# HUD keys follow each game (batch B4 and the MS-6 HUD items)

Rules from the static measurement of the executables and hooks. Done in this PR: Armada I sprite lookup order (#1729),
the race opt-in reset (#1729), the shared button colours and the per-command colour must-stop (#1782), the trade label
place and the recycle label (#1761), `commandNames` (#1793), `showOnlyIfHasTech` (#1958), Armada I's editor build
lists (#1793) and the Mine branch cleanup (#1738).

## Follow-ups

- [ ] `selectHighlight` (FO3, FO4, Roots; #1755): the local player's own selected or hovered units of a flagged class draw their lit hull with the team colour as the ambient term in place of the scene ambient (a stronger factor when selected than when hovered). Needs a per-unit hull ambient (like the fade slots in `render/hulls/fade.rs`). FO3 takes a literal false default where FO4 and Roots take the engine parent class's value; STA64 builds no parent class apart from `#include`, so both read the same in STA64.
- [ ] FO buff bar (`showEffectIcon`, `hasNegativeEffectOnOwner`, `showAsEffectIcon`; #1728): up to ten icons in the single-unit display, positive extra weapons first, then own flagged weapons, then negative effects; green or red tint, blinking in the last seconds. Needs the sim view to expose extra-weapon grants with their casting weapon and time left, and the line-of-sight and slow statuses.
- [ ] Armada I `keymapLabel` build hotkeys (#2002): each build action of the install's `Input.map` queues the build-list class whose `keymapLabel` equals the action name (case-sensitive), when its button is enabled. Needs an `Input.map` reader.
- [ ] Button colours (#1782): Armada I's cinematic and control buttons, the radar filter, pause box and objectives buttons still use STA64's own colours, and only the Armada II UI profile multiplies the panel group in display space; every standard button should take the shared set the same way. FO4 and Roots: a special weapon's button draws a recharge wipe when the hook option is on (option source not traced).
- [ ] Trade label (#1761): `isBuy` with a resource other than dilithium or metal shows the lowest integer in the original (a division by zero); STA64 shows zero. Recycle label: the original takes the first selected live own yard even when its rate is zero; STA64 skips yards without a rate.
- [ ] Trade label lift: the original's few pixels are screen pixels; STA64's are HUD pixels (they match at the HUD's own scale). Bench question on #1772 with the Default font size.
- [ ] `buttonSlot` zero or absent (#1782): no special button in the Armada II family; STA64 still shows one except for replace weapons. Check each class's own menu (cloak detection, self-destruct, cannons, launchers) before removing buttons.
- [ ] `infoSingleCaptainTextArea` (#1782): stock Armada II prints a planet's population (or that it is uninhabitable) there and nothing for other objects; STA64 puts the captain row and the construction rig job.
- [ ] `isHero` info-bar marker (#1764), the nebula grid square in the footprint overlay (#1969), the FO avatar box icon and tooltip (#1755) and the module dialog details (#1961, partly in PR #2029): not started.
- [ ] Recrew gate (#1730): the HUD already asks the sim's own `recrew::recrews`, so a button the sim refuses cannot show; the remaining question is whether that gate should key on the class label instead of the profile.
- [x] Offscreen frames (windowless GPU test frames, local only) on stock Armada II, FO4 Evolution and Armada I: trade and recycle labels are white, centred at the button foot; command, build-item and special buttons share one tint set (unavailable build items and specials greyed the same way); FO4 Evolution's command grid draws normally.
- [ ] In the windowless test harness a few special-weapon buttons on stock Armada II and FO4 Evolution draw their text fallback instead of art; the harness may not apply the race sprite table. Check in a full game frame (outside this PR's changes).
- [ ] `installed_stock_hud_renders_on_gpu` with the FO profile on FO4 Evolution fails its hovered hull readout check (a percent sign where the test expects none); the test was written against another FO install (outside this PR's changes).
