# The last commanded special's beneficial flag (PR #2309)

## Follow-ups

- [ ] `beneficial`, last-special flag writers: the engine's salvage process and an internal re-issue of a special order also store a targeted commanded special and so write the flag; STA64 has neither path, so its writer list is not complete (read from the executable, static).
- [ ] `beneficial`, last-special flag on capture: the engine's craft process constructor zeroes the flag; whether a capture (or another owner change) builds a new process and so clears it is not read. STA64 keeps the flag across an owner change.
