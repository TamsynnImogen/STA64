# buttonSlot: special-weapon buttons follow the owner's tech tree (PR #2488)

## Needs your check

- [?] Fleet Operations 4 and Roots: the hook's lookup of a special whose tech item the tree does not list is not read. STA64 keeps its button (the installs' own trees list few specials, so hiding them would empty the palette); the stock engine and the 3.x hook hide an unlisted one. Bench (#1772): a special absent from the tree under Roots.
- [?] The Armada II engine's tech tree is one per team; STA64 has a single tree for the match. A mission that gives teams different trees would gate specials per team only once the tree is per team.

## Follow-ups

- [ ] Fleet Operations 4 and Roots: the requirement lists of a tech item flagged to hide a button (which tree syntax sets the flag is not read; the hook's button policy name suggests `buttonHideUnavailable`) also hide the special's button while unmet.
- [ ] Special-weapon hotkeys: the unit under the cursor at a press is left out of a multi-craft merge, becomes the target and filters the buttons by the weapons' target keys. Needs the special-weapon input actions first (#2052); no hotkey exists to carry the cursor unit.
