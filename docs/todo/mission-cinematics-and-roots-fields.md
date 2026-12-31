# Mission cineractives follow the Roots Lua loader (#2036, #2028 B3)

## Follow-ups

- [ ] Roots content whose `RTS_CFG.h` lacks `CINE_SOUND_DAMPENING` gets no sound damping in a cineractive; the Roots engine has a default of its own for the absent key (read from the executable, static), which STA64 does not apply yet.
- [x] A `Cineractive.active = true` from inside `cineractiveFinish` keeps the new cineractive running; the original loader clears its flag after the finish, under the new one. No stock use is known (#2028). (accepted: Edge case with no stock use)
- [x] The entity forms of `lookAt` / `lookFrom` accept every entity; the loader ignores entities that are not game objects. Which STA64 entities those are is not mapped (#2028). (accepted: Edge case on entity forms of lookAt with no stock use)
- [x] `update` still gets the game time as a second argument; the loader passes none. Harmless for scripts that ignore it (#2028). (accepted: Harmless extra argument)
- [x] The engine's cineractive end also resumes the music and restores the director's cut when no cineractive runs; a redundant `Cineractive.active = false` sends only the Roots full-volume `MuteSounds(1)` (#2028). (accepted: Redundant active=false edge with minor effect)
