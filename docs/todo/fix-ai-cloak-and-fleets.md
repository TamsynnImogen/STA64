# Computer players cloak and keep formation

## Needs your check

- [?] A match against a hard computer player of a race that cloaks (stock Armada II and Roots): its fleets set off cloaked, stay together, and in Roots show themselves when they or an ally near them are under attack. In stock Armada II and Fleet Operations a cloaked fleet that arrives for an attack without a chosen target decloaks once it has picked an enemy (STA64's own; the original's attack routine asks for a commanded target); compare what the original's fleet does there.

## Follow-ups

- [ ] Armada I: `EASY_`, `MEDIUM_`, `HARD_AI_CLOAK_PERCENT` and `cfg_MIN_MOVE_DISTANCE_FOR_CLOAK` are read by its engine too; its routine is not compared, and its computer players do not cloak for moves (`computer_cloak` in `sta_sim` `specials/rules.rs`).
- [ ] Stock Armada II and Fleet Operations: that a computer player's cloaked craft decloaks once an attack without a target has picked an enemy is interim (`decloak_attackers` in `sta_sim` `specials/mod.rs`). The original's attack fleet gets an attack order without a target when it arrives, and its attack routine decloaks only for a target the order names (read from the executable, static); an idle craft shows itself when an ally near it fights. Find what ends the wait there in play (the end of the fleet's attack stage, the cloak's energy, or something not read yet), and put that in the place of STA64's rule.
- [ ] Fleet Operations 3, 4 and Roots: a computer player asks its starbase again and again for a pod that only yards research (`isResearchedByYard`), is refused every time, and that starbase builds nothing else. A fix with its test is on the parked branch `fix/ai-build-economy` (`left_to_yards` in `sta_sim` `tech.rs`, asked by `buildable` in `sta_ai` `skirmish/mod.rs`); next: finish its tests and open it as a PR of its own.
- [ ] Stock Armada II, where a build is paid when it starts: the yards of a computer player spend the money for a station while its builder is still on the way, so the station may never start. The same branch keeps that cost back in `economy`. In the matches run so far it was no clear gain: more stations, but one side built far fewer warships. Next: compare several more seeds with and without it, and drop it unless it is better.
- [ ] Stock Armada II: a computer player loses many colony ships that it sends at planets the enemy holds, one after the other. Find out whether the original stops sending them, or sends them with an escort.
