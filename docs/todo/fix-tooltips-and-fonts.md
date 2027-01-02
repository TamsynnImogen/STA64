# Tooltips and fonts follow the installed game

## Follow-ups

- [ ] Fleet Operations 4 and Roots: four more special-weapon classes list costs in their button's tooltip through the same routine as the replacement weapon; which classes they are and which keys they show is not read (`replacement_cost` in `ui/hud/model/build_page.rs`).
- [?] Fleet Operations looks: the tooltip box's opacity, its text size and the names on the ship icons of a Roots selection on screen, against the original at one window size; all are read from the hooks only.
- [x] Armada I: script titles, subtitles, tooltips and chat lines keep STA64's own size; only the HUD's own labels take the game's font rule (`stock_tip` in `render/sprite_font.rs` leaves Armada I out). Give them the rule too. (done in fix/assets-leftovers)
