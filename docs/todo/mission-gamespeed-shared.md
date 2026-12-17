# Game speed: one shared setting for player and script (part of #2028)

- [ ] Client UI: STA64 has no in-match speed control (the original has one in the game's options) and a network game has no player speed choice at all: add one as a lockstep write of the same setting (`CommandKind::GameSpeed`), host only in a network game. (#2028)
- [ ] Interim, an STA64 rule: the player's choice offers 0.5x, 1x and 2x of the profile's default setting, and "0.5x" writes half the default, rounded up, so it is not half where the default is odd. The shell's own setting steps are not offered: offer the setting values themselves, labelled by their ratio to the default. (#2028)
