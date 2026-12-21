# buttonSlot: special-weapon button places as the original (PR #2403)

## Needs your check

- [?] Special-weapon buttons, possible gate: which name the Armada II family engine looks a weapon's technology up under. Some stock special weapons are not listed in the stock tech trees under their own name, so hiding a special whose own name the tree does not list (STA64's reading) could hide buttons the original shows; read the weapon class's project field before building the gate (open line in docs/todo/odf-roots-special-buttons.md).
- [?] Special-weapon button lighting: the original counts only the craft that may fire the weapon now (lit when all of those have it on in stock Armada II, when any has under the hooks); STA64 counts every selected craft with the weapon's mode. Whether a craft whose weapon is on counts as able to fire it is not read.
- [?] Armada II family: a weapon without `special` set is a regular weapon there (the craft's regular fire and range count it, whatever its class), but STA64 counts a replace, resource, cloak or point-defence weapon as a special by its class alone, so such a weapon neither fires as a regular weapon nor has a button. Shipped data has a few replace weapons with `special = 0` (all at slot 0, so no button is lost); check what the engine's regular fire does with them before following it.

## Follow-ups

- [ ] FO 4 and Roots: the hook also hides a special's button while its own tech-tree item is not possible or a requirement list flagged to hide is unmet; STA64 does not apply it to special buttons.
- [ ] Opt-in data flag (suggestion): a weapon without `special` set has no button in the Armada II family, as in the original; a mod flag could give such weapons their button. The same holds for the seventh special of a single craft, which falls into the never-shown first palette place: an opt-in flag could show it.
