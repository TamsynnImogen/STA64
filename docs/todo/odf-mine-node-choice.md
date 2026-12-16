# Freighters choose their resource node as each game does (PR #2132)

## Needs your check

- [x] Bench (#1772), Fleet Operations 3.x, 4.0 and Roots: a computer player's freighter beside a strong enemy group still takes the nearest node (STA64 weighs no threat there). Measured on the bench on Roots: the same freighter told to mine without a node took the nearest node with and without an enemy group parked on it. Fleet Operations 3.x and 4.0 not run (same hook routine, read from the executable).
- [x] Bench (#1772), stock Armada II: a computer player's freighter passes a nearer node under enemy strength for a farther one (the threat penalty is visible). Measured on the bench: with an enemy group parked on the nearer node it went to the farther one, twice; with the group moved away it took the nearer one.
- [x] Bench (#1772), Sta2Classic, Fo3 and FleetOps4: a loaded freighter told to mine without a node unloads first and only then picks, from the station. Measured on the bench on stock Armada II: a loaded freighter beside a far node flew to the mining station, unloaded, and then mined the node nearest the station. Roots (Fo4): picks from where it stands and goes home only when full (read from the executable, static; see odf-freighter-dropoff).

## Follow-ups

- [ ] Computer player's resource priority: the preferred set (nodes holding the resource the team needs most) needs a lockstep source. The priorities live in the AI's build plan; either the AI sends its priority order to the sim with a command, or the sim derives it once the engine's priority update is read in full. Until then only the race rule fills the preferred set. (#2028, #1731)
- [ ] Planets on the threat map: the engine adds a planet bonus from the computer player's build plan (AIP); not modelled, and whether planets also count their hull there was not read.
- [ ] Threat map details not read: the engine's helper for the diagonal spread (STA64 divides the side spread by the engine's constant), the parser's values for an absent `AI/strategic_AI_config.txt` entry (STA64: no threat map without a cell size, no spread without the other two), the cell origin and rounding (STA64 truncates to whole units), and a node off the grid (the engine reads past it; STA64 reads no threat).
- [ ] Seen record: whether the engine's seen bit counts a confirmed ally's sight; STA64 records what a seat sees with its allies' sight.
- [ ] Node order: the engine walks nodes in the order they registered; STA64 walks ascending entity id (equal while ids follow creation; not determinable statically).
- [x] A freighter whose node runs out of its cargo's resource while it still carries some: the engine picks a node at once, keeps the carried type where the new node has it and otherwise switches it and empties the hold (read from the executable, static). STA64's mining step does the same since odf/roots-dry-no-node; checked in odf/mine-order-differences.
- [ ] Player freighters still skip nodes whose class the interface ignores (`fleet_policy.ignore_interface`) when they pick at an order in Armada I and Native; the Armada II family pick does not test it, as the engine's routine does not (whether another layer does: not determinable statically).
- [x] Roots, a stopped marked freighter with no node: done in odf/mine-order-differences. It keeps its Mine order without a node and looks for a node every update (read from the executable, static).
- [ ] Skirmish AI (`sta_ai`): still picks named nodes with its own per-node cap; the original computer player orders Mine without a node, which would now reach this rule. Kept for playability until the computer player's resource priority has a lockstep source (line above); tracked in odf-mine-order-differences.
- [ ] Armada I: its freighter node choice is a different routine, not read; it keeps the nearest node, chosen at the order.
