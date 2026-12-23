# Input map: aimed specials from hotkeys, held engine controls, double-click channels

## Needs your check

- [?] Roots and stock Armada II: give a special that needs a target `special = 0` and a `wc_` block in a mod's input map. Select two ships that carry it, press its key over empty space and click an enemy: both ships should fire at it.
- [?] Roots: bind a command hotkey pair to a `LeftBtnDblClk` line in a mod's input map. A double click on empty space should give the command once; a single click nothing.

## Follow-ups

- [ ] INTERIM: the double-click channels use STA64's own 0.4 s window (the selection's), from the second press until that button's release; the original's window, whether its double-click bit stays set while the button is held and whether a third click counts again are not traced (executable, static read wanted).
- [ ] A held control's chord with no lines never presses it in STA64 (it would hold for ever); the original's reading of an empty chord for a held control is not traced.
- [ ] The stop pair of `commandHotkeys` stays unbound: STA64's own stop key gives stop (pending decision; see `docs/todo/odf-command-hotkeys.md`).
- [ ] A held control's pair gives its command on every drawn frame, so the order rate follows the frame rate (as the original's per-frame input poll does); no throttle.
