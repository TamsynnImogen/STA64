# Right clicks and shortage lines (hud/click-context)

- [ ] Armada I: which owner a right click asks for a disguised unit, and in which order a build button names what is short, are not read; both keep STA64's earlier rule (`context.rs`, `production/afford.rs`).
- [ ] Armada I: whether the armed Attack command takes an ally's or a neutral's unit is not read; it stays refused.
- [ ] The armed Guard command refuses a unit by its real owner (`ui/hud/pick.rs`, `guard_ward`), and so does the target test of a special weapon's hotkey (`ui/hud/special_hotkeys.rs`), so their cursors can still tell a disguised enemy. Which owner the engine asks there is not read.
- [ ] Roots: for one pair of a carrier's switch and a target's class the executable offers no attack action, armed or by click (read from the executable, static). STA64 offers it. Name the pair's keys and add the exception to `context.rs`.
- [ ] Armada I: whether an attack ends when its target is captured or shows another owner is not read; it stays (`relations.rs`, `attack_ends_with_the_view`).
- [?] Armada I: whether a computer player goes for an enemy that shows its own or an ally's colours is not read. STA64 leaves it alone (interim; `sta_ai`, `skirmish/mod.rs`).
