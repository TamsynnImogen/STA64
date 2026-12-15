# Mission fleets (PR #2044)

## Needs your check

- [?] Mission fleets: a siege fleet in a stock Armada II mission gathers short of its target, breaks through the defences and holds at the destination; an attack fleet moves in the X formation and attacks (bench K1 of #2028).
- [?] Mission fleets, Roots: a siege fleet breaches as soon as its last-added ship reaches the rally point, and every ship assaults (bench, #2028).

## Follow-ups

- [ ] Mission fleets (B1b, sim group extensions): the sim's warp move has no move mode, so a warp send ignores `SetStayInFormationWhileMoving`.
- [ ] Mission fleets (B1b): no order forms a group up in place; the fleet sets the formation and makes a formation move to its centre.
- [ ] Mission fleets (B1b): a ship leaves its fleet on a player's single-ship move (Roots: also on wormhole, build, mine and colonize orders, and some human-only orders); the mission host does not see player orders.
- [ ] Mission fleets (B1b): a member whose attack target differs from its leader's on two consecutive checks leaves the fleet; the view does not show attack targets.
- [ ] Mission fleets (B1b): defenders skip ships repairing others (Fleet Operations hook: also ships on their way to repair or warping alone); the view does not show a craft's current order.
- [ ] Mission fleets (B1b): a cloaking spotter's alert status is not set.
- [ ] Mission fleets: the leader of a stay-in-formation move that dies is replaced by the sim's group takeover (ADR 0011 G9); the original halts the fleet until its time-out (inferred, bench K1).
- [x] Mission fleets: the fleet's leader speed cap applies to every group leader in the sim, the original's only to fleet leaders (same effect for fleet moves). (accepted: Same effect for fleet moves)
- [ ] Mission fleets: the converter does not name the defend fleet class's methods, so a mod DLL's calls on one are not converted.
- [ ] Mission fleets: fleet weeding keeps derelict (uncrewed) members; the engine drops them. Use `derelict::latched` when weeding.
- [ ] Mission fleets: the defend fleet's random point moves in 3D with height unclamped; the engine keeps it on the terrain.
