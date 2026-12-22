# Follow-ups from the pitch limits' map-depth variants (#2258)

- [ ] [A2 FO3 FO4 Roots] Offer the map depth in the game setup menus, presets and lobby (shallow, normal, deep), where the original's setup offers it; in FO3, FO4 and Roots the hook's `GAME_OPTIONS_MAP_DEPTH` entry decides whether the control shows (shipped data hides it, a classic mod can show it).
- [ ] [A2 FO3 FO4 Roots] Client and AI readers of the combat band still use the plain pair whatever the match's depth: the order-point lift clamp and the camera band (`OverviewCfg::height_bounds`), the computer players' height bounds, the mission map corners (`Map.min.y`/`Map.max.y`, plain in a scripted mission anyway).
- [?] [A2 FO3 FO4 Roots] Whether the saved-game rule (a loaded save keeps the bounds it stored) needs more than the option the save carries: STA64's save keeps the depth, not the bounds.
