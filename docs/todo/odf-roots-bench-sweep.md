# Roots bench results: race colours, Doppler, gate sounds, hover bracket

## Follow-ups

- [ ] Roots "Team Colors" graphics option (off by default in the original): with it off, hulls and projections show no team or race colour at all (measured). STA64 always draws the team colour. Whether to add the option, and its default, is Cedric's decision.
- [ ] `buttonSlot`, every Armada II profile: a palette press goes to every selected craft whose weapon is researched, also one that is recharging, short of energy or has its weapons switched off (read from the executable, static), and such a craft keeps the order; STA64 leaves those craft out of the press (`ui/hud/commands.rs` `special_ready_members`), and its sim refuses an order it cannot carry out now. Read how long the original keeps the order before following it.
- [ ] The popup palette mode is a player option of the palette (off by default in Roots, measured): a palette feature, continues the line in docs/todo/odf-special-hotkeys.md.
