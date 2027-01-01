# The race's interface table wins over the common one

## Needs your check

- [?] Armada I's three resource icons in the player's colour: the original was seen with a red player only. Times a blue one the stock icons, which have hardly any blue, come out nearly black. Look at one frame of the original with a blue player (`ui/hud/stock/info.rs` `tint_resource_icons`).

## Follow-ups

- [ ] The objectives panel and the bridge scene read the common interface table only; in the originals they look in the same list as the rest of the HUD, where the race's definition wins (read from the executable, static; `ui/objectives_panel.rs` and `ui/bridge_scene.rs` `load_art`, `table.gui`).
- [ ] Selection marks, readouts, rank marks and the other pictures drawn in the world read the common interface table only; which list the originals look in for them was not read (`render/overlays/`, `table.gui`).
- [ ] `RaceDef::interface_sprites_override_global` (`sta_content::race`) is read and used by nothing; drop the field once the open batch branches that build `RaceDef` by hand are merged, and keep `interfaceSpritesOverrideGlobal` among the known keys (`sta_content::coverage`).
- [ ] A race's sprite line whose picture is missing still hides the common table's sprite of that name in the originals (the order is read from the executable, static; the effect is inferred); STA64 falls back to the common one (`render/gui_sprites.rs` `art_tinted`).
