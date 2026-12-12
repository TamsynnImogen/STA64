# Follow-ups from button borders and their ODF tints (wp/group12-button-borders, 2026-12-12)

- [?] `[FO]` Bench (#1772): with no `colorBorder*` keys in the install's shared button ODF, does the original draw the objectives okay and pause unpause border pictures black, not at all, or untinted? STA64 draws nothing in that state (INTERIM).
- [?] `[A2 FO]` Bench (#1772): is a panel button's normal state its art times `colorNormal` (darker) or untinted? Decides whether the face tint takes the ODF colours directly instead of the hover and pressed ratios.
- [ ] `[A2 FO]` Border pictures of the minimap filter buttons (`minimapShipFilterBorder`, `minimapStationFilterBorder`) and of the replay panel (`restartBorder`, `pauseBorder`, `slowBorder`, `normalBorder`, `fastBorder`): not drawn; the default names and the replay panel are not built yet.
- [ ] `[A2 FO]` The comm, message and drop-player dialogs' `<name>BorderImage`: STA64 has none of these dialogs yet.
- [ ] `[A2 FO]` The objectives okay button's engine default border name is not read (a cfg that names none draws no border, INTERIM).
- [ ] `[A1]` The cinematic window's comm and menu buttons (`cinematicCommBorder`, `cinematicMenuBorder` and their default names): not drawn; measure which picture and tint they take.
- [ ] `[A1]` The engine's per-command border table is read with an inferred entry layout (every command gets the standard border); confirm the first command's entry.
- [ ] `[A1]` `buttonBorder` absent: none, inferred from the class start value (INTERIM).
- [ ] `[A1 A2]` Face-then-border draw order is inferred from the call order (which sprite each call draws is not traced); the border tint multiplies in linear light, the original in display values (close for these colours, not compared).
