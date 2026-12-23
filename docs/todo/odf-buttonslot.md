# buttonSlot: special-weapon button places as the original (PR #2403)

## Needs your check

- [x] Special-weapon buttons, possible gate: the engine looks a weapon's technology up under the weapon class's project id, which is the weapon's own ODF name (the lookup is by project id, read from the executable; the stock trees list specials under their own names, read from data); the few stock specials a stock tree leaves unlisted are weapons the engine reaches through other commands (colony pods) or only missions use. STA64 hides an unlisted special in stock Armada II and 3.x (done in odf/button-slot-gate).
- [x] Special-weapon button lighting: the original counts only the craft that may fire the weapon now (lit when all of those have it on in stock Armada II, when any has under the hooks); STA64 counts every selected craft with the weapon's mode. Whether a craft whose weapon is on counts as able to fire it is not read. (done in odf/buttonslot-ready-craft: the light and the plain-press switch-off count only those craft; the open question is in docs/todo/odf-buttonslot-ready-craft.md)
- [?] Armada II family: a weapon without `special` set is a regular weapon there (the craft's regular fire and range count it, whatever its class), but STA64 counts a replace, resource, cloak or point-defence weapon as a special by its class alone, so such a weapon neither fires as a regular weapon nor has a button. Shipped data has a few replace weapons with `special = 0` (all at slot 0, so no button is lost); check what the engine's regular fire does with them before following it.

## Follow-ups

- [x] FO 4 and Roots: the hook also hides a special's button while a requirement list of its tech item that is flagged to hide is unmet; STA64 applies only the item's own not-buildable flag (docs/todo/odf-button-slot-gate.md). (done in #2515: `TechTree::hidden_by_unmet_requirement`, asked by the palette in `ui/hud/commands.rs`)
- [ ] Opt-in data flag (suggestion): a weapon without `special` set has no button in the Armada II family, as in the original; a mod flag could give such weapons their button. The same holds for the seventh special of a single craft, which falls into the never-shown first palette place: an opt-in flag could show it.
