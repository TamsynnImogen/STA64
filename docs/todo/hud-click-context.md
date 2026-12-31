# Right clicks and shortage lines (hud/click-context)

- [ ] Armada I: which owner a right click asks for a disguised unit, and in which order a build button names what is short, are not read; both keep STA64's earlier rule (`context.rs`, `production/afford.rs`).
- [ ] Armada I: whether the armed Attack command takes an ally's or a neutral's unit is not read; it stays refused.
- [ ] Armada I: whether an attack ends when its target is captured or shows another owner is not read; it stays (`relations.rs`, `attack_ends_with_the_view`).
- [?] Armada I: whether a computer player goes for an enemy that shows its own or an ally's colours is not read. STA64 leaves it alone (interim; `sta_ai`, `skirmish/mod.rs`).
