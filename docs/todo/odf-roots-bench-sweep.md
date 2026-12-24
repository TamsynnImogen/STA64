# Roots bench results: race colours, Doppler, gate sounds, hover bracket

## Follow-ups

- [ ] Roots "Team Colors" graphics option (off by default in the original): with it off, hulls and projections show no team or race colour at all (measured). STA64 always draws the team colour. Whether to add the option, and its default, is Cedric's decision.
- [ ] `buttonSlot`, every Armada II profile: a palette press goes to every selected craft whose weapon is researched, also one that is recharging, short of energy or has its weapons switched off (read from the executable, static), and such a craft keeps the order; STA64 leaves those craft out of the press (`ui/hud/commands.rs` `special_ready_members`), and its sim refuses an order it cannot carry out now. Read how long the original keeps the order before following it.
- [ ] The popup palette mode is a player option of the palette (off by default in Roots, measured): a palette feature, continues the line in docs/todo/odf-special-hotkeys.md.
- [ ] 3D sound fade, Roots: near the maximum distance a gate's sound was measured quieter than the inverse-distance rule STA64 uses gives, and still faintly audible just past it, where STA64 is silent; read or measure the curve (`audio/mixer.rs` `DistanceModel::gain`, every positional sound).
- [ ] Sounds that follow their object: warp sounds and an explosion or hit on a moving ship still stay where they started (`audio/sfx.rs`); read which of them the original attaches to an object.
- [ ] Muting by sight: the original applies the rule it has for a gate's sound to every sound attached to an object (read from the executable and the hooks, static); STA64 mutes gate sounds only, since a cloaking ship's own sound would then hang on when STA64 drops the ship from view.
- [ ] A preset (tactical) camera view of Evolution and Roots keeps the listener at the camera's own height; STA64 knows only the cineractive one.
- [?] Roots selection bars and hover bracket were measured on own craft only; STA64 does the same for stations, foreign and unowned units with bars. Check those, and whether special energy ever gets a bar.
- [ ] The bracket's absolute size follows the engine's selection effect rule (read from the executable, static); only its ratio by `shieldScale` is measured. Compare one craft side by side.
- [ ] Evolution still shows the interim marker on selected and hovered units; its selection visual is not measured.
