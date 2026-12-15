# Mission state queries for mods (#2028, B7a)

## Follow-ups

- [ ] Armada II `GetRealShieldPercent`: the original answers the raw shield points it recorded while a shield-disabling effect holds the shields at zero; the sim keeps no such record, so STA64 answers the fraction.
- [ ] Armada II `GetCurrentCommand`: only stop, attack, special attack and wormhole are told apart; every other command (mining, building, repairing, transporting, guarding) answers go. Needs a command view in the sim.
- [ ] Armada II `GetCombatSpeed`: the team's engine upgrade factor is not applied (the class's combat speed is answered).
- [x] `<System>Active/Destroyed` (both games): the sim does not take a system offline when its hit points run out, so the queries read zero hit points as offline; once the sim models damage taking systems offline, drop that stand-in. (accepted: Stand-in until sim takes systems offline at zero hit points)
- [x] `<System>Disabled` (both games): a system that a script switched off and that was then destroyed answers false (the sim keeps one off bit for both causes). (accepted: Edge case: switched-off then destroyed system answers false)
- [x] `IsEnabled` (both games): a plan load queued this tick counts as enabling even when the hub will not find the file. Done in #2028 C7/C8 (`mission/query-fidelity-host-feeds`). The original enables at once on a plan load, whatever the file (read, static).
- [x] Armada II flag queries: no Armada II flag can exist until the flag actions are opened to Armada II (B7b). (accepted: Blocked by opening flag actions to A2 (B7b))
- [x] Armada II `Add*`/`Set*` resource calls could now clamp to `MAX_*` from `RTS_CFG.h` (`Rules::team_caps`); left as they are. Done in #2028 C7/C8 (`mission/query-fidelity-host-feeds`).
- [x] Out-of-range team numbers (relations, `GetBiomatter`, both games' AI queries in Armada I) raise; the original reads past its tables (undefined). (accepted: Out-of-range team numbers undefined in original)
- [?] Armada I `IsOdf` with a `.odf` suffix: the original's compare is a plain case-ignored string match, but whether its stored class name carries the suffix is not established; STA64 answers false for the suffixed name. (C7: the stored name is inferred to be the script's name without `.odf`, cut to eight characters, so a longer name would never match; STA64 compares the whole name.)
