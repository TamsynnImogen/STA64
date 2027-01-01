# The race's interface table wins over the common one

## Follow-ups

- [ ] Armada I: why the icons of the three resource readouts show the common table's sprite while every other picture seen shows the race's (measured; the mechanism was not read). STA64 marks these three pictures by hand (`ui/hud/stock/info.rs` `spawn_separate_resources`, `GuiImageSource::GuiCommonFirst`); other pictures may follow the same rule.
- [ ] The objectives panel and the bridge scene read the common interface table only; in the originals they look in the same list as the rest of the HUD, where the race's definition wins (read from the executable, static; `ui/objectives_panel.rs` and `ui/bridge_scene.rs` `load_art`, `table.gui`).
- [ ] Selection marks, readouts, rank marks and the other pictures drawn in the world read the common interface table only; which list the originals look in for them was not read (`render/overlays/`, `table.gui`).
- [ ] `RaceDef::interface_sprites_override_global` (`sta_content::race`) is read and used by nothing; drop the field once the open batch branches that build `RaceDef` by hand are merged, and keep `interfaceSpritesOverrideGlobal` among the known keys (`sta_content::coverage`).
- [ ] A race's sprite line whose picture is missing still hides the common table's sprite of that name in the originals (the order is read from the executable, static; the effect is inferred); STA64 falls back to the common one (`render/gui_sprites.rs` `art_tinted`).
