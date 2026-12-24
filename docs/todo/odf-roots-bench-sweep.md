# Roots bench results: race colours, Doppler, gate sounds, hover bracket

## Follow-ups

- [ ] Roots "Team Colors" graphics option (off by default in the original): with it off, hulls and projections show no team or race colour at all (measured). STA64 always draws the team colour. Whether to add the option, and its default, is Cedric's decision.
- [ ] `buttonSlot`, every Armada II profile: a palette press goes to every selected craft whose weapon is researched, also one that is recharging, short of energy or has its weapons switched off (read from the executable, static), and such a craft keeps the order; STA64 leaves those craft out of the press (`ui/hud/commands.rs` `special_ready_members`), and its sim refuses an order it cannot carry out now. Read how long the original keeps the order before following it.
- [ ] The popup palette mode is a player option of the palette (off by default in Roots, measured): a palette feature, continues the line in docs/todo/odf-special-hotkeys.md.
- [x] 3D sound fade, Evolution and Roots: a square between the minimum and maximum distance, silent at the maximum, from the lowered listener, without `rolloffFactor` (read from the hook and its sound system, static; it gives the levels measured in Roots). Ambient loops follow it too.
- [ ] Sounds that follow their object: warp sounds and an explosion or hit on a moving ship still stay where they started (`audio/sfx.rs`); read which of them the original attaches to an object.
- [x] Muting by sight: every sound attached to an object is silent while the player does not see it, in the whole Armada II family; a muted one keeps no track of the object (review of #2558).
- [x] Muting by sight works without an `audio.odf` too (review of #2558).
- [x] Sounds that start muted are counted apart from the audible ones and take no voice from them (review of #2558).
- [ ] A preset (tactical) camera view of Evolution and Roots keeps the listener at the camera's own height; STA64 knows only the cineractive one.
- [?] Roots selection bars and hover bracket were measured on own craft only; STA64 does the same for stations, foreign and unowned units with bars. Check those, and whether special energy ever gets a bar.
- [ ] The bracket's absolute size follows the engine's selection effect rule (read from the executable, static); only its ratio by `shieldScale` is measured. Compare one craft side by side.
- [ ] Evolution still shows the interim marker on selected and hovered units; its selection visual is not measured.
- [ ] Sounds of an object, stock Armada II and FO 3.x: the return into sight and stock's distance end are read, not measured. That FO 3.x cuts none by distance is read from its hook, but that its sound system holds the level beyond the maximum distance is only inferred from that system's documentation, and that its ambient loops count only seen objects is taken over from stock and Roots. Compare a gate's sound far away and when lost from sight.
- [ ] The bound on muted voices (`audio/mixer.rs` `MUTED_VOICES`, and the separate limiter in `audio/sfx.rs`) is STA64's own: a sound dropped by it while unseen does not come back when its object is seen. It has no test, being inside the real audio device (review of #2558).
