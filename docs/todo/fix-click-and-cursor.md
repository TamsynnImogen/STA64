# The ringed ship is the one you click (`fix/click-and-cursor`)

- [ ] The aimed special weapon's own target test, in the cursor and in the game (`specials/a2/targets.rs`), asks a disguised unit's real owner, so its cursor can still tell a disguise. The hotkey's test asks the owner it shows. Which one the engine's fire test asks is not read.
- [ ] STA64's own rule: with a unit of the selection replaced by a refit or a replacement weapon, the Armada II family's armed command is dropped too, as for any new selection (`hud/pick.rs`, `drop_on_new_selection`). Whether the original does is not read.
