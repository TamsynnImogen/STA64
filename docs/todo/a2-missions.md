# Armada II missions play through

## Needs your check

- [?] A mission that stopped early at a call with a handle it never set now goes on past it (run of the converted mission).
- [?] A mission's camera zoom looks right beside the original: STA64 keeps the player's pitch where the original zooms along a parabola.

## Follow-ups

- [ ] `tried_warp_team_N` is not fed: the engine sets it to 1 when a craft of the team takes a warp command and never resets it (Armada II, read from the executable, static). The sim's `Ordered` event names only a warp move of a single unit, so a group's warp has to reach the mission runtime first (`api/a2/team_strength.rs`).
- [ ] `entity:giveOrder(Order.Go, Path)` ends at the last point of a path that loops; the A1 and A2 `Goto` calls patrol it. Read what the loader's order does with the path's type first (`api/entity_action.rs`).
