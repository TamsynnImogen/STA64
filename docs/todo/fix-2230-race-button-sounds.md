# In-game button sounds from the race ODF (PR #2237)

## Needs your check

- [?] In-game button sounds: in a match with a mod whose races ship their own `<race>_click` and `<race>_rollover` files (Tammy's playtest mods, #2230), HUD buttons click and roll over with the played race's sounds, and the log names a missing file once at match start, not per click.

## Follow-ups

- [ ] Random side: the original takes the HUD configuration and the button sounds of a random local side from a fixed first stock race; check which race STA64's `LocalRace` uses for a random side and match it (read from the executable, static; STA64 not traced). Tracked in #2230.
- [ ] Command palette hotkeys: the original plays the in-game button click when a palette command is chosen by key; check whether STA64's palette hotkeys click (read from the executable, static; STA64 not traced). Tracked in #2230.
- [ ] Shell "repeated lookups" of #2230: not reproduced from the code (UI sound names are resolved once per mount, a missing name is logged once); needs the testers' log. Tracked in #2230.
- [ ] Armada I in-game button sounds: its engine has no race keys and its own button sound rule is not traced (profile paused). Tracked in #879.
- [ ] In-game dialogs (Escape menu, objectives and other windows shown while `UiContext::Hud`): check whether the original's in-game dialogs use the race button class or the menu button class; STA64 now clicks them with the race sound. Tracked in #2230.
- [ ] An empty authored `clickSound` or `rolloverSound` falls back to the name default in STA64; the original probably keeps the empty name (logged, then the engine's own sound). Not measured. Tracked in #2230.
