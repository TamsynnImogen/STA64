# A failed command no longer closes the game (PR #2997)

## Follow-ups

- [ ] The other panels that hold kit widgets redraw without an order against the widget kit (`KitSet`): the editor panels, the mod manager, the Admiral's Log, the display panel, the controls page, the cheat line. The kit's own commands now tolerate a removed widget, so none of them can end the program that way; order each before the kit when it is next touched, so the kit handles the new widgets in the frame of the redraw.
- [ ] Other systems still queue plain `commands.entity(e).insert/remove` on entities a screen redraw can remove (`frontend/shell_art.rs`, `frontend/screens/preview.rs`). They are ordered after the redraws today; the program's handler logs a failure there instead of ending. Automated playtests still end on such a failure; in players' logs look for "the program carries on" lines and fix the pairs that show up.
