# In-game button sounds from the race ODF (PR #2237)

## Follow-ups

- [ ] Command palette hotkeys: the original plays the in-game button click when a palette command is chosen by key; check whether STA64's palette hotkeys click (read from the executable, static; STA64 not traced). Tracked in #2230.
- [ ] In-game dialogs (Escape menu, objectives and other windows shown while `UiContext::Hud`): check whether the original's in-game dialogs use the race button class or the menu button class; STA64 now clicks them with the race sound. Tracked in #2230.
