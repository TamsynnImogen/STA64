# Nebula tooltips (PR #3045)

## Needs your check

- [?] Nebula tooltip (Roots, Armada II): rest the pointer on a nebula in sight; its name or tooltip text shows, later the longer text. In the originals, check the same spot, how far from the middle it still shows, and whether an explored nebula out of sight has one (STA64: none).
- [?] Armada I: the pick leaves nebulae out (read from the executable, static). Check in the game that resting the pointer on a nebula shows nothing.

## Follow-ups

- [ ] A nebula made in the match can still be box-selected when a player owns it; the originals' nebulae ignore the interface (`crates/sta64_ui/src/input/select.rs`).
