# Mission fleets (PR #2044)

## Needs your check

- [?] Mission fleets: a siege fleet in a stock Armada II mission gathers short of its target, breaks through the defences and holds at the destination; an attack fleet moves in the X formation and attacks (bench).
- [?] Mission fleets, Roots: a siege fleet breaches as soon as its last-added ship reaches the rally point, and every ship assaults (bench).

## Follow-ups

- [x] Mission fleets (B1b): a ship leaves its fleet on a player's single-ship move (Roots: also on wormhole, build, mine and colonize orders, and some human-only orders); the mission host does not see player orders.
- [x] Mission fleets (B1b): a member whose attack target differs from its leader's on two consecutive checks leaves the fleet; the view does not show attack targets.
- [x] Mission fleets (B1b): defenders skip ships repairing others (Fleet Operations hook: also ships on their way to repair or warping alone); the view does not show a craft's current order.
- [x] Mission fleets (B1b): a cloaking spotter's alert status is not set. (done: green alert)
- [x] Mission fleets: the leader of a stay-in-formation move that dies is replaced by the sim's group takeover (ADR 0011 G9); the original halts the fleet until its time-out (inferred, bench K1).
- [x] Mission fleets: the fleet's leader speed cap applies to every group leader in the sim, the original's only to fleet leaders (same effect for fleet moves). (accepted: Same effect for fleet moves)
- [ ] Mission fleets: the converter does not name the defend fleet class's methods, so a mod DLL's calls on one are not converted.
- [x] Mission fleets: fleet weeding keeps derelict (uncrewed) members; the engine drops them. Use `derelict::latched` when weeding. (the line was wrong: no removal test of the script fleets reads the derelict state, only the player's own fleets do (read from the executable, static); STA64 keeps them, now with a test)
- [x] Mission fleets: the defend fleet's random point moves in 3D with height unclamped; the engine keeps it on the terrain. (the line was wrong about the height: the engine leaves it free and keeps x and z inside the map less `MAP_EDGE_BUFFER` (read from the executable, static); done so)
