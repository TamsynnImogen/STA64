# Mission state queries for mods (#2028, B7a)

## Follow-ups

- [ ] Armada II `GetRealShieldPercent`: the original answers the raw shield points it recorded while a shield-disabling effect holds the shields at zero; the sim keeps no such record, so STA64 answers the fraction.
- [ ] Armada II `GetCurrentCommand`: only stop, attack, special attack and wormhole are told apart; every other command (mining, building, repairing, transporting, guarding) answers go. Needs a command view in the sim.
- [ ] Armada II `GetCombatSpeed`: the team's engine upgrade factor is not applied (the class's combat speed is answered).
- [ ] `<System>Active/Destroyed` (both games): the sim does not take a system offline when its hit points run out, so the queries read zero hit points as offline; once the sim models damage taking systems offline, drop that stand-in.
- [ ] `<System>Disabled` (both games): a system that a script switched off and that was then destroyed answers false (the sim keeps one off bit for both causes).
- [ ] `IsEnabled` (both games): a plan load queued this tick counts as enabling even when the hub will not find the file.
- [ ] Armada II flag queries: no Armada II flag can exist until the flag actions are opened to Armada II (B7b).
- [ ] Armada II `Add*`/`Set*` resource calls could now clamp to `MAX_*` from `RTS_CFG.h` (`Rules::team_caps`); left as they are.
- [ ] Out-of-range team numbers (relations, `GetBiomatter`, both games' AI queries in Armada I) raise; the original reads past its tables (undefined).
- [?] Armada I `IsOdf` with a `.odf` suffix: the original's compare is a plain case-ignored string match, but whether its stored class name carries the suffix is not established; STA64 answers false for the suffixed name.
