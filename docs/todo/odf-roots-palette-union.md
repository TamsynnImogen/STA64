# Special weapon palette: mixed selections as in the original (PR #2352)

## Needs your check

- [?] Bench (#1772): which palette mode stock Armada II, FO 3.x and FO 4 run by default (Roots measured: the fixed panel) (the palette at the cursor or the fixed panel), which decides how often the unit under the cursor takes part in a press.
- [?] Bench (#1772): what "on" means for a special that is not a toggle, and what a plain press on its lit button does; STA64 reads "on" as the sim's active special or point-defence state.
- [x] Bench (#1772): which weapon classes build the hooks' ranged object affector family, whose mode test leaves out `buttonSlot`; STA64 compares `buttonSlot` for every class in the Fleet Operations builds. (measured in Roots: the slot is compared for that family too, as STA64 does)
- [?] Bench (#1772): what happens when more craft carry a button's weapon than the press's order holds (the order's fixed capacity); STA64 orders all of them.
- [x] Stock Armada II lights a button when every craft that may fire its weapon now has it on, and a plain press switches it off on those of them that have it on; STA64 counts every selected craft that carries it, ready or not, for both. Whether a craft with the weapon on counts as able to fire it (an active toggle drained of energy) decides the difference. (done in odf/buttonslot-ready-craft for every Armada II profile: only the craft that may fire now count; the open question is in docs/todo/odf-buttonslot-ready-craft.md)

## Follow-ups

- [x] Special-weapon hotkeys: added from the input map (`ui/hud/special_hotkeys.rs`). The unit under the cursor at the press is left out of the givers when two or more craft are selected, an aimed special fires straight at it, and the weapon's target keys decide whether the press acts. Correction: the hotkey path skips `showInMultiSelect` and the technology checks; those apply to the palette buttons only (executable and hooks, static). The popup palette mode is in `docs/todo/odf-special-hotkeys.md`.
- [x] Special-weapon buttons, FO 4 and Roots: the hooks' button check asks the technology item's flagged requirement lists; which tech-tree syntax sets the flag is not read. (done in #2515: the requirement's `buttonHideUnavailable` attribute, read in `sta_content` `techtree.rs` and asked by the palette)
- [ ] The palette's button cap: stock packs the buttons that have a mode to the front of the palette and caps them at its width times its height; STA64's stock bar keeps its own cell capacity.
