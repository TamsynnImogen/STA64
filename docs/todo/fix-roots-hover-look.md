# Hover bracket, unit tooltips and panel bars as in Fleet Operations and Roots

## Needs your check

- [?] Roots: rest the pointer on another player's ship and wait for the short text. The hook gives the owner's name alone there (read from the hook, static; that the text is the player's name is inferred); STA64 shows the ship's name and class. Giving it needs the players' names in the HUD's feed.
- [?] Fleet Operations and Roots: the bars over a unit scale with the HUD sheet's canvas height (inferred from one window size). Compare their height with the original at another window size.

## Follow-ups

- [ ] The verbose tooltip over an own unit ends with what its capacity asks for in the Fleet Operations hooks (read from the hooks, static); STA64 leaves that out.
- [ ] The info bar's hull and shield values have no percent sign in Roots (measured); STA64 writes one for the whole Armada II family (`percent_sign` in `crates/sta64_ui/src/ui/hud/stock/infobar.rs`). Check the other games before changing it.
- [ ] The empty part of the unit panel's hull and shield bars is the bar's own picture in the `...DisableColor` in Roots (measured); STA64 fills the whole rectangle with that colour (`sprite_bar` in `crates/sta64_ui/src/ui/hud/stock/info.rs`).
- [ ] The bars over a unit look a little paler in STA64 than in Roots (measured side by side; cause not found, perhaps the additive blend in linear light).
