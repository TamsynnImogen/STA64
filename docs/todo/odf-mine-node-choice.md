# Freighters choose their resource node as each game does (PR #2132)

## Needs your check

- [x] Bench (#1772), Fleet Operations 3.x, 4.0 and Roots: a computer player's freighter beside a strong enemy group still takes the nearest node (STA64 weighs no threat there). Measured on the bench on Roots: the same freighter told to mine without a node took the nearest node with and without an enemy group parked on it. Fleet Operations 3.x and 4.0 not run (same hook routine, read from the executable).
- [x] Bench (#1772), stock Armada II: a computer player's freighter passes a nearer node under enemy strength for a farther one (the threat penalty is visible). Measured on the bench: with an enemy group parked on the nearer node it went to the farther one, twice; with the group moved away it took the nearer one.
- [x] Bench (#1772), Sta2Classic, Fo3 and FleetOps4: a loaded freighter told to mine without a node unloads first and only then picks, from the station. Measured on the bench on stock Armada II: a loaded freighter beside a far node flew to the mining station, unloaded, and then mined the node nearest the station. Roots (Fo4): picks from where it stands and goes home only when full (read from the executable, static; see odf-freighter-dropoff).

## Follow-ups

- [x] Computer player's resource priority: the preferred set (nodes holding the resource the team needs most) needs a lockstep source. Done in odf/ai-resource-priority: the computer player sends its build plan and AIP tendencies as a command, the sim ranks the team's resources from them and its stock at each pick, as the engines do (read from the executables, static). (#2028, #1731)
- [ ] Planets on the threat map: the engine adds a planet bonus from the computer player's build plan (AIP); not modelled, and whether planets also count their hull there was not read.
- [ ] Seen record: whether the engine's seen bit counts a confirmed ally's sight; STA64 records what a seat sees with its allies' sight.
- [x] Node order: the engine walks nodes in the order they registered; a node registers when it is created and leaves the list in place when it goes (read from the executables, static). STA64 walks ascending entity id, handed out in creation order and never reused, so the orders are one; checked in odf/giveorder-last-differences with a test (a node created after another was removed).
- [x] A freighter whose node runs out of its cargo's resource while it still carries some: the engine picks a node at once, keeps the carried type where the new node has it and otherwise switches it and empties the hold (read from the executable, static). STA64's mining step does the same since odf/roots-dry-no-node; checked in odf/mine-order-differences.
- [x] Roots, a stopped marked freighter with no node: done in odf/mine-order-differences. It keeps its Mine order without a node and looks for a node every update (read from the executable, static).
- [x] Skirmish AI (`sta_ai`): still picks named nodes with its own per-node cap; the original computer player orders Mine without a node. Done in odf/ai-resource-priority for the Armada II family; Armada I and Native keep the named nodes.
- [ ] Armada I: its freighter node choice is a different routine, not read; it keeps the nearest node, chosen at the order.
