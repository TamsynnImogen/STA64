# Armada II missions play through

## Needs your check

- [?] A mission that stopped early at a call with a handle it never set now goes on past it (run of the converted mission).
- [?] A mission's camera zoom ends at the original's height (the angle differs on purpose, `docs/DIFFERENCES.md`, "Mission scripts").
- [?] A mission is not lost or won at once through a call on a handle it never set: such a call now answers as for the handle 0, as an unresolved label already does. Where the nil comes from a call STA64 itself failed or does not bind, the answer is wrong; the mission report lists these calls by name and count in its `invalid` field (`sta_mission::progress`, the calls answered for no object), next to `failed` and `missing`: a tester's report of a mission that ends too early settles it when a call listed there is the one its ending rule asks.
- [?] `moons_team_N` counts what the original counts: STA64 counts the live objects of a class with a resource that the team owns; whether a moon takes its miner's team in STA64 as in the original is not checked.
- [?] A Roots mission on a map without a team table starts with the header's stocks as in the original (read from the executable, static; not seen in play).

## Follow-ups

- [ ] `tried_warp_team_N` is not fed: the engine sets it to 1 when a craft of the team takes a warp command and never resets it (Armada II, read from the executable, static). The sim's `Ordered` event names only a warp move of a single unit, so a group's warp has to reach the mission runtime first (`api/a2/team_strength.rs`).
- [ ] `entity:giveOrder(Order.Go, Path)` ends at the last point of a path that loops; the A1 and A2 `Goto` calls patrol it. Read what the loader's order does with the path's type first (`api/entity_action.rs`).
- [ ] Armada I exports the moon variables too; whether its engine counts into them is not read, and STA64 leaves them at their start value there (`api/a2/team_strength.rs`).
- [ ] A header that has some of the `STARTING_*` entries but not all: the original keeps its compiled value for a missing one, STA64 takes zero (`start_stock::family_start`).
