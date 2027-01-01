# Mining: beam pulses and the campaign difficulty (PR #2194)

## Follow-ups

- [x] Campaign difficulty control: STA64 reads the level from the settings file only. Where each original's menus set the single-player difficulty is not measured; add the control there (and a hardcore choice where the game has one). (done in fix/campaign-difficulty: a choice on every game's Game options page, hardcore in every game but Armada I; the original's own dialog is open in `fix-campaign-difficulty.md`)
- [x] The campaign difficulty's other readers (damage, special-weapon fire, computer-player handicaps) are not applied; only mining reads it. (done in fix/campaign-difficulty: damage and special-weapon fire; the computer players' handicaps go by their own level, not the campaign's, read from the executables, static)
