# Follow-ups from button borders and their ODF tints (wp/group12-button-borders, 2026-12-12)

- [?] `[FO]` Bench (#1772): with no `colorBorder*` keys in the install's shared button ODF, does the original draw the objectives okay and pause unpause border pictures black, not at all, or untinted? STA64 draws nothing in that state (INTERIM).
- [x] `[A2 FO]` Answered by bench batch 1 on stock Armada II: a panel button's normal state is its art times `colorNormal`, hover is art times `colorMouseOver`; the face takes the ODF colours directly (#1860, `docs/todo/fix-1860-button-normal-tint.md`).
- [ ] `[A2 FO]` Border pictures of the minimap filter buttons (`minimapShipFilterBorder`, `minimapStationFilterBorder`) and of the replay panel (`restartBorder`, `pauseBorder`, `slowBorder`, `normalBorder`, `fastBorder`): not drawn; the default names and the replay panel are not built yet.
- [ ] `[A2 FO]` The comm, message and drop-player dialogs' `<name>BorderImage`: STA64 has none of these dialogs yet.
- [ ] `[A2 FO]` The objectives okay button's engine default border name is the pause box's default (read from the executable, static) but not applied yet: a cfg that names none draws no border (INTERIM). Apply it as `pause_box.rs` does.
- [ ] `[A1]` The cinematic window's comm and menu buttons (`cinematicCommBorder`, `cinematicMenuBorder` and their default names): not drawn; measure which picture and tint they take.
- [ ] `[A1]` `buttonBorder` absent: none, inferred from the class start value (INTERIM).
- [ ] `[A1 A2]` Face-then-border draw order is inferred from the call order (which sprite each call draws is not traced); the border tint multiplies in linear light, the original in display values (close for these colours, not compared).
