# An attack order decloaks ships (fix/attack-order-decloaks)

- [?] Stock Armada II: a computer player's fleet that arrives cloaked gets an attack without a target, which leaves it cloaked and silent beside the enemy until it gets a target or a ship of it is hit while idle; ships that arrive cloaked after a warp move wait there too. Both are read from the executable, static, and STA64 does the same. Watch one such fleet in the original.

## Follow-ups from the computer matches

- [ ] Fleet Operations 3, 4 and Roots: a computer player asks its starbase again and again for a pod that only yards research (`isResearchedByYard`), is refused every time, and that starbase builds nothing else. A fix with its test is on the parked branch `fix/ai-build-economy` (`left_to_yards` in `sta_sim` `tech.rs`, asked by `buildable` in `sta_ai` `skirmish/mod.rs`); next: finish its tests and open it as a PR of its own.
- [ ] Stock Armada II, where a build is paid when it starts: the yards of a computer player spend the money for a station while its builder is still on the way, so the station may never start. The same branch keeps that cost back in `economy`. In the matches run so far it was no clear gain: more stations, but one side built far fewer warships. Its own test fails where a build is paid when it starts. Next: find out why, compare several more seeds with and without it, and drop it unless it is better.
- [ ] Stock Armada II: a computer player loses many colony ships that it sends at planets the enemy holds, one after the other. Find out whether the original stops sending them, or sends them with an escort.
