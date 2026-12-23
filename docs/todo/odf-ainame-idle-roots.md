# aiName: Roots idle routines, repair gates and the computer red-alert pursuit (PR #2521)

## Needs your check

- [?] Roots: the repair drone (the install's only repair-ship class, which names the craft controller) no longer searches or repairs, idle or ordered; confirm on the bench that it repairs nothing next to a damaged ally, idle and ordered (#1772).
- [?] Roots: a repair ship naming the repair ship controller at medium movement autonomy with a damaged ally just outside beam range stays put and keeps the target indefinitely; confirm on the bench (#1772).
- [?] Roots: a marked freighter of a human player now goes back to mining after every finished move and once built, not only after a stop; confirm in a skirmish that freighters moved by hand return to mining at once (#1772).

## Follow-ups

- [ ] The computer player's red-alert idle pursuit of the craft routine (every Armada II family game) is not built: a computer craft at red alert, of a class that may attack, outside an AI fleet (or in one that allows it) and not held by the engine's blocker, attacks the target its idle pick holds (the attack order without a target) or else a live enemy that hit it within the last second. Stock and the 3.x and 4.0 hooks skip it while cloaked and for scout-flagged craft; Roots also while cloaked, and its scout-flagged craft that drew no scouting fall through into it. Needs a seam: the sim does not know a craft's AI fleet or that fleet's flag (they live in `sta_ai`), the blocker's meaning is not established, and the scout draw is `sta_ai`'s; the A1 branch (`alert::a1`) is the model. Under Roots it is the only answer of a computer craft at medium or low autonomy to an attacker.
- [ ] The repair order's flag: STA64 treats every `Order::Repair` as a player's flagged order (it closes in at medium autonomy under Roots); the flag of the computer player's and of a mission script's repair orders in the original is not read, nor the player palette's (inferred set).
- [ ] A repair ship that ignores a repair order still goes through the after-order bookkeeping (it leaves its movement group, a wormhole post or a decommission ends); the original's command preamble does its own bookkeeping, not compared.
- [ ] Roots' marker freighter rule: STA64's idle test is its own composition of the orders it keeps (no course, target, attack, scripted job, mining, repair, transport, decommission, rig work, wormhole passage); the original tests the stop state. Whether a mission's computer seats (STA64's idle seats) count as computer players for it is not established; STA64 takes only skirmish computer seats.
- [ ] Roots: the colony ship leaves its AI fleet when it starts to colonize, and the craft's busy test for the computer player changed; both AI-side, not built.
