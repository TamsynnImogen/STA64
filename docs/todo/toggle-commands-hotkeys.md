# Toggle commands and the command hotkey table

- [ ] Bench (checklist issue #1772): which command buttons the original draws active besides transport and recrew, and what an "off" press does on them; confirm the transport button lights while a selected unit transports.
- [ ] Bench (#1772): whether the transport button stays lit (and a press stops) when the transporting unit has the command disabled (crew floor); STA64 does not model the per-unit enabled check for the active state.
- [x] Bench (#1772): Fleet Operations `isToggledOn`, what changes on a special-system button with it set: the button shows on (lit) from the start and stays so; the weapon does not act because of it (read from the hooks, static; #2021).
- [ ] `commandHotkeys` labels STA64 has no key action for yet: the alert levels, movement and special-weapon autonomy levels, rally, harvest and start trade. Their pairs are skipped; the patrol key still sets a yard's rally point (STA64's own). (build-ready: no per-game rule needed: STA64 key actions)
- [x] The stop label's pair is not read from the table: STA64's own stop key (`input/orders.rs`) gives it in every case. (accepted: STA64 own stop key is a deliberate choice)
- [ ] Read control bindings from the install’s `Input.map`. A mod that rebinds a label there still gets STA64’s fixed key. (build-ready: no per-game rule needed: read the install's Input.map)
