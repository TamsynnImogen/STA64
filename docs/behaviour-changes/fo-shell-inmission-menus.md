# PR #1901: Fleet Operations in-mission Escape Menu, Save/Load, Warning modal, and headless UI capture

Evidence grade: read from the executable, static (Fleet Operations hook VCL forms and shell dialog scaling across FO 3.x, FO 4, and Roots: identical normalized 4:3 coordinates across 800x600 and 1200x900) and measured on the bench (Roots 5.0Z12). Stock Armada II (`Sta2Classic`), Armada I, and the Native profile (`lcars`) are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| In-game Escape menu (`ui::ingame_menu`) | Fo3, FleetOps4, Fo4 (`UiProfile::FleetOps`) | Generic centred panel over dimmed match | 4:3 art-aligned layout over the mounted options backdrop with centred pill column and bottom-left Return to Game button | Matches the Fleet Operations in-mission options form |
| Save / Load screens (`ui::save_menu`) | Fo3, FleetOps4, Fo4 (`UiProfile::FleetOps`) | Generic arranged panel | 4:3 art-aligned layout over the mounted save/load backdrops with three-button footer and bottom save-name field | Matches the Fleet Operations Save/Load dialog framing |
| Confirmation modal (`ingame_menu`, `save_menu`) | Fo3, FleetOps4, Fo4 (`UiProfile::FleetOps`) | Generic kit dialog | 438x174 (normalized 4:3) Warning modal over the mounted two-button dialog art with properly wrapped, unclipped prompt text and Yes/No pills | Matches the Fleet Operations Warning modal while avoiding the original's clipped prompt text |
| Headless UI frame capture (`STA64_UI_SCREEN`) | All | Front-end top-level screens only; profile/theme resolved only when `STA64_UI_MAP` was set | Adds Options sub-pages (`graphics`, `sound`, `game`, `controls`) and in-mission overlays (`ingame-menu`, `ingame-confirm`, `ingame-options`, `save`, `load`, `save-confirm`) and always resolves profile, theme, and strings from `--install-root` | Enables end-to-end headless visual verification of all menus against mounted installs |
