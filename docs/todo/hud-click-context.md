# Right clicks and shortage lines (hud/click-context)

- [ ] Armada I: which owner a right click asks for a disguised unit, and in which order a build button names what is short, are not read; both keep STA64's earlier rule (`context.rs`, `production/afford.rs`).
- [ ] Armada I: whether the armed Attack command takes an ally's or a neutral's unit is not read; it stays refused.
- [ ] The armed Guard command refuses a unit by its real owner (`ui/hud/mod.rs`, `guard_ward`), and so does the target test of a special weapon's hotkey (`ui/hud/special_hotkeys.rs`), so their cursors can still tell a disguised enemy. Which owner the engine asks there is not read.
- [ ] Roots: for one pair of a carrier's switch and a target's class the executable offers no attack action, armed or by click (read from the executable, static). STA64 offers it. Name the pair's keys and add the exception to `context.rs`.
- [ ] Armada II family: the engine also counts a derelict as neutral when it compares the attacker's view of the target, so an attack ends when its target becomes a derelict, and an attack ordered on a derelict ends when it is crewed again (read from the executable, static). STA64 goes on shooting (`relations.rs`, `views_of_target`).
- [ ] Armada I: whether an attack ends when its target is captured or shows another owner is not read; it stays (`relations.rs`, `attack_ends_with_the_view`).
