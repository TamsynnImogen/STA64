# Stores, yields and refunds

## Needs your check

- [?] Armada I: how long after the shot a mining beam brings its load (bench). STA64 moves it on the tick of the shot.

## Follow-ups

- [ ] Roots: grey out the decommission button of a ship or station while an enemy boarding party is on its way to it (read from the executable, static). The order is refused already; the player's view does not say which units a party flies to (`transport_rows` has the carriers that transport now, not the parties under way), so it needs a new row there.
- [ ] Armada I: how much a moon without an authored amount holds at the start. STA64 uses its own amount (`RICHNESS` in `crates/sta_sim/src/economy/mod.rs`). Not read; Armada I is paused.
- [ ] Armada I: a freighter without a mining beam mines at a built-in rate in STA64. The engine moves dilithium only with a beam's hit, so such a freighter should bring nothing; no shipped freighter was checked for it.
- [ ] Armada I: a mining ordnance whose `damageBase` lists two to five values. STA64 takes the first; which value the engine leaves in the sixth place is not read.
- [ ] Decide whether to accept as a difference: a header that leaves out a `MAX_*` entry. The engines then read zero, and the team can hold none of that resource, whatever it earns or is given (read from the executable, static). STA64 sets no maximum for it (`Economy::store_cap`). No shipped header leaves one out; an entry of 0 is followed as written.
- [ ] Armada II family: the crew a crew-giving resource weapon or an unloaded crew cargo adds does not stop at the team's crew capacity in STA64. Whether it does in the engines is not read.
