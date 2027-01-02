# The tech tree's buttons, and instant replacements on built objects

## Needs your check

- [?] Roots: finish the first shield or weapon upgrade at a science station. A moment later the next level can be researched.

## Follow-ups

- [ ] Armada I and II, text tech trees: an item that cannot be built leaves a gap on the build page (`build_layout` in `crates/sta64_ui/src/ui/hud/model/build_page.rs`). In Armada II and Roots the palette moves the later buttons up when one has no content (read from the executable and the hooks, static). Check one page in each game, then drop the gap.
- [ ] Dominion War: a research station of one race has no free slot for any of its upgrades (`ResearchBlock::NoSlot` with no pod on it), so they stay greyed. Compare how the original finds the slots of that station. `crates/sta_sim/tests/tech_walk_install.rs` lists such items as "without a place".
