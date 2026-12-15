# Freighters mine at the node's rate, one pool per resource on a node, holds per resource (#1811)

## Needs your check

- [?] Freighter yield: bench (#1772) a stock Armada II freighter at a moon (per second, against the node's rate times the race factor) and a race with a factor other than 1.
- [?] Supply on a shared moon: bench (#1772) a Fleet Operations supply freighter mining a dilithium or tritanium moon that also holds supply (a full supply hold per trip; the dilithium pool untouched).

## Follow-ups

- [ ] Single-player difficulty factor on mining: the engines multiply a human team's freighter and orbital yield by the `RTS_CFG.h` easy and hard mining modifiers in single player; not applied (with the AI handicap, #916).
- [ ] Mining beam duty cycle: the original mines only while a mining-beam ordnance lives (part of each shot delay); STA64 mines every tick of the mining phase.
- [ ] Roots direct-credit mining beams (Fo4, #1786): a freighter whose mining-beam ordnance has `spriteDuration` exactly 0 banks what it mines instead of hauling it.
- [ ] Trickle and orbital defaults (#1786): trickle on non-planet nodes, hook-specific defaults for station multipliers and node rates, orbital income always banked as metal, an orbital station's first handled resource with an amount.
- [ ] Cost and payout factors for the AI handicap (#916).
- [ ] Computer player: the skirmish AI balances freighters across nodes by each node's own resource, not by the resource each freighter would take there.
- [ ] The drawn mining beam and the weapon range a freighter works at are still chosen by the node's own resource, not the one the freighter mines there.
- [ ] Fleet Operations freighters' `resourcesCanHandle` is read only under Sta2Classic; the hold rule gives the same choice on the installed data, but a mod freighter with a hold its `resourcesCanHandle` does not name would mine that resource.
- [ ] Armada I freighter mining rate: Read how often the Armada I mining beam fires a new shot on a moon and set STA64's Armada I mining rate from that cycle and the beam's `damageBase` entry. (fix: Armada I has no fixed mining rate: the freighter's mining beam moves, once per beam shot, an amount equal to the sixth entry of the beam weapon's `damageBase` list, capped by what the moon holds and by the freighter's free cargo space (its capacity minus its load), and takes the same amount off the moon. STA64 should derive the A1 rate from the freighter's mining weapon (that `damageBase` entry per shot over the beam's firing cycle) instead of a fixed figure; read from the executable, static)
