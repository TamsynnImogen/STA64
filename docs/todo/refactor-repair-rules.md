# Repair rules in one place (SIM-84)

## Needs your check

- [?] Stock Armada II, team game: does the original offer a team mate's repair yard (pointer, right-click) to a damaged ship, and does the ship then repair there? STA64 offers it and then refuses the order.

## Follow-ups

- [ ] Stock Armada II repair yards: `yards` and `yards_offered` in `crates/sta_sim/src/repair/rules.rs` disagree about a team mate's yard. Once the original is checked, correct the wrong one in a PR of its own and drop `yards_offered`: every other game has the same answer in both.
