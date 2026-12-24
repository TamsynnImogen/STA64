# Command hotkeys from the install's input map (PR #2489)

## Needs your check

- [?] Roots: select a ship and press the keys the install's input map gives the alert, autonomy and trade pairs of the command hotkey table; each should act as a click on that command's button. Check that a key held with an extra modifier the map excludes does nothing, and that rebinding repair under Controls moves the repair pair to the new key.
- [?] Stock Armada II and Fleet Operations 3.x: the recrew and repair keys still work as before (now from the install's input map).

## Follow-ups

- [x] `commandHotkeys` pairs whose command STA64 could not give from the palette: the cancel command has its act and pair now; capture already had both (command acts PR, leftovers in `docs/todo/odf-command-hotkeys-acts.md`).
- [ ] `commandHotkeys` stop pair: STA64's own stop key gives stop, so the table's stop pair is not bound from the input map; a mod that moves stop in its input map keeps STA64's key. Decide whether the map's stop key should replace STA64's in the Armada II family.
- [x] Input map mouse lines: the left, middle and right button lines are tested like key lines.
- [x] Input map mouse position and speed channels are no key of a chord: a line naming one adds no condition (executable, static; Roots small batch PR). The double-click channels are held from the second click (input map leftovers PR; window in `docs/todo/odf-input-map-leftovers.md`).
- [x] Input map keys given by their place in the engine's key table: a key word starting with a digit is a place in the table, whose full order is now in code (executable, static; Roots small batch PR).
- [x] Input map key names for the pause and print screen entries: the pause entry is the Pause key; the print screen entry is the system request code (Print Screen with Alt held), plain Print Screen cannot be bound in the original. STA64 keeps the plain key for that name, a recorded divergence (executable, static; Roots small batch PR).
- [x] Input map built-in controls: a pair naming one of the engine's held controls gives its command on every frame its chord holds (STA64: orders and toggles on the press only, a map pick re-armed while held); every other pair on the press (executable, static; `input_map::HELD_CONTROLS`, input map leftovers PR).
- [x] Roots: every Fleet Operations hook opens the input map through its own file system, so a mod folder's copy wins over the install's, as STA64 does through its file system (hooks, static).
- [ ] STA64's other fixed keys (camera, groups, menus, cinematic skip) still do not follow the install's input map; only the command hotkey table's labels do.
- [ ] Input map reader edge cases where STA64 is lenient: a `}` that is indented ends the block (the original wants it at the start of the line and misreads the rest), and a malformed or over-long block is skipped to its `}` (the original reads its remaining lines as new blocks).
- [x] Map-driven table keys skip STA64's modifier guard: `KeyBindings::game_just_pressed` refuses a press while the group, centre, reveal or move-mode modifier is held, but a control's chord (`input_map::Control::just_pressed`) does not check them, so a map chord without a `-` line for such a modifier also fires while it is held. Decided: map chords follow the original, which has no such guard; a mod that wants a chord refused under a modifier writes a `-` line for it.
- [x] A map key that is also one of STA64's fixed non-command keys (camera, groups, menus) fires both; the original shares keys the same way, but no test covers the overlap.
- [x] (test added) No test covered a mod layer's input map replacing the install's (ADR 0004 D2, D6); `commands.rs` tests read one install only.
