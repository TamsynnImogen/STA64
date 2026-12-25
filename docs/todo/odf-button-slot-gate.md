# buttonSlot: special-weapon buttons follow the owner's tech tree (PR #2488)

## Needs your check

- [x] Fleet Operations 4 and Roots: the hook's lookup of a special whose tech item the tree does not list. Answered (hooks, static): no item, no button; done in the Roots small batch PR (`odf/roots-small-batch`). Its own check line is in `docs/todo/odf-roots-small-batch.md`.
- [?] The Armada II engine's tech tree is one per team; STA64 has a single tree for the match. A mission that gives teams different trees would gate specials per team only once the tree is per team.

## Follow-ups

- [x] Fleet Operations 4 and Roots: the requirement lists of a tech item flagged `buttonHideUnavailable` also hide the special's button while unmet (hooks, static; done in the Roots small batch PR).
- [x] Special-weapon hotkeys: the unit under the cursor at a press is left out of a multi-craft merge, becomes the target and filters the buttons by the weapons' target keys. Needs the special-weapon input actions first (#2052); no hotkey exists to carry the cursor unit.
