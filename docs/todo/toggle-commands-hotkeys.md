# Toggle commands and the command hotkey table

- [ ] Bench (checklist issue #1772): which command buttons the original draws active besides transport and recrew, and what an "off" press does on them; confirm the transport button lights while a selected unit transports.
- [ ] Bench (#1772): whether the transport button stays lit (and a press stops) when the transporting unit has the command disabled (crew floor); STA64 does not model the per-unit enabled check for the active state.
- [x] Bench (#1772): Fleet Operations `isToggledOn`, what changes on a special-system button with it set: the button shows on (lit) from the start and stays so; the weapon does not act because of it (read from the hooks, static; #2021).
- [x] `commandHotkeys` labels STA64 has no key action for: every pair now takes its label's keys from the install's input map, so the alert, autonomy, rally, harvest, trade, recycle and other pairs press their commands where STA64 can give them from the palette (odf/command-hotkeys). What stays open is in docs/todo/odf-command-hotkeys.md.
- [x] The stop label's pair is not read from the table: STA64's own stop key (`input/orders.rs`) gives it in every case. (accepted: STA64 own stop key is a deliberate choice)
- [x] Read control bindings from the install’s `Input.map`: read for the command hotkey table's labels in the Armada II family (odf/command-hotkeys); STA64's other fixed keys (camera, groups, menus) still do not follow it, see docs/todo/odf-command-hotkeys.md.
