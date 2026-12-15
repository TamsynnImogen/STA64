# Roots mission API batch L2: seats and session, deterministic slotType (PR #2123)

## Follow-ups

- [ ] `Game.gameSpeed` answers the session's speed setting (speed factor divided by `GAMESPEED_SCALING`) once the session speed reaches mission Lua at a turn boundary and is recorded with the mission trace, so a restored mission reads the same; until then it answers the profile's default setting. Read from the loader source and the executable, static. (#2028, L2)
- [ ] A Roots session starts at the profile's default speed setting (`cfgDEFAULT_GAMESPEED` times `GAMESPEED_SCALING`, relative to real time); STA64 starts every session at real time. Read from the executable, static. (#2028)
- [ ] `player.slotType` of a scripted mission's own computer seats: the kind the original gives them is not read; STA64 answers the normal computer level (interim). Read from the executable, static, still to do. (#2028, L2)
- [ ] `Player.isAI = b` on a seat whose lobby kind a script made human: later Armada II `SetIsAITeam` calls set its AI flag as given; whether the original's AI step then runs such a seat is not read. Read from the executable, static, still to do. (#2028, L2)
- [ ] `cfgDEFAULT_GAMESPEED` and `GAMESPEED_SCALING` on Armada I, Fleet Operations 3.x and Fleet Operations 4: STA64 uses the compiled values there; whether those engines (or the Fleet Operations hooks) read either key is not read yet, so the cfg entries leave the profiles unverified. Read from the executable, static, still to do. (#2028, L2)
