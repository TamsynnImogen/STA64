# Regular shots cost special energy

- [ ] `[A1]` Whether a regular shot costs special energy in Armada I, and which of the two `specialEnergyCost` keys a launched special takes there, was not compared; STA64 charges specials only and takes the launcher's key first.
- [ ] `[A2 FO3 FO4 Roots]` The computer does not look at the energy a regular gun needs when it weighs a fight; whether the originals' does was not read.
- [x] `[A2 FO3 FO4 Roots]` The weapon picture on the info panel is tinted by the weapon's own `specialEnergyCost`, so a regular gun that is silent for want of energy looks ready. Which cost the original compares was not read (`crates/sta64_ui/src/ui/hud/stock/weapon_icons.rs`). (done in fix/weapon-icon-reload: the picture compares the weapon's cost plus its ordnance's, read from the hooks, static.)
