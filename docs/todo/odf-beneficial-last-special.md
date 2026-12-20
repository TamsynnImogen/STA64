# The last commanded special's beneficial flag (PR #2309)

## Follow-ups

- [ ] `beneficial`, last-special flag writers: the engine's salvage process and an internal re-issue of a special order also store a targeted commanded special and so write the flag; STA64 has neither path, so its writer list is not complete (read from the executable, static).
- [x] `beneficial`, last-special flag on capture: the flag lives in the craft's process, which the engine builds only when the craft is created or loaded; a capture by boarding and every other owner change go through the team change alone and keep it (stock, the three hooks; the Roots engine leaves those routines unchanged; read from the executable and the hooks, static). STA64 keeps it too (#PRNUM).
