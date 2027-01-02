# Records for settings, input map and HUD layouts

- [ ] [Roots FO3 FO4] HUD layout families read by STA64 are graded partial: check the layout rules against these games' own engine and hooks, then raise the grade.
- [ ] [A2 FO3 FO4 Roots] The communications menu, the drop-player and player-loading panels and the build box take no layout keys from `gui_*.cfg`; the pointer a panel names (`<panel>DefaultCursor`) is not applied.
- [ ] [A2 FO3 FO4 Roots] STA64 takes camera, zoom, scroll, modifier and mouse controls from its own bindings, not from the input map.
- [ ] [A1] The input map's command words are not read; only its build words are. The second key file is not read.
- [ ] [A1 A2 FO3 FO4 Roots] Settings graded no and likely visible: scroll speeds and accelerations, the far and near clip planes per detail level, the chunk defaults, the stardate, the text and button colours of the Fleet Operations line.
- [ ] [?] Developer switches in the config headers are graded no although the released games may do nothing with them: measure, then mark those without an effect `ignored`.
- [ ] [?] An input map word or a layout key counts as read by a game when its program or files hold it; that the game acts on it was not checked one by one.
