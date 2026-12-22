# Special-weapon hotkeys from the input map (PR #2513)

## Needs your check

- [?] Roots and stock Armada II: select two ships that carry a special with a `wc_` block in the install's input map. Press its key with the cursor over empty space, over an enemy ship and over one of the two selected ships; an aimed special should start its pick, fire at the enemy at once, and fire only from the other ship at the hovered one. A special that needs no target should do nothing with an enemy under the cursor.

## Follow-ups

- [ ] INTERIM: an aimed special whose weapon has no palette button (no `special`, `buttonSlot` of zero, not possible yet) does nothing when its key is pressed over empty space; the original starts that weapon's target pick. STA64's pick is the palette button's.
- [ ] INTERIM: the hotkey's show test takes absent `targetEnemyCraft`, `targetEnemyBuildings`, `targetAlliedCraft` and `targetAlliedBuildings` keys as the generic fire test does (enemy keys on, allied off); the defaults the show test itself reads are not traced.
- [ ] The hotkey's button state "requirements unmet" (the multi-weapon requirement) is not modelled: a press switches on whenever no giver has the weapon on.
- [ ] Special-weapon hotkeys work where the stock HUD loaded the install's command data (the input map is read with it); STA64's own HUD look reads no input map.
- [ ] STA64 counts a planet as no craft in the hotkey's show test (its own reading of the original's craft test).
- [ ] The build-hotkey controls (`bc_` labels, an item's ODF name after the prefix) are not read; STA64 takes build keys from `hotkeyLabel` only.
- [ ] The popup palette mode (opened at the cursor, the hovered unit left out of the merge and taken as the target) is not modelled; STA64's palette is the fixed panel.
- [ ] Key collisions: STA64's own default keys still fire beside a special-weapon control on the same key. In the Armada II family the formation keys (F1 to F3) and, while Shift queues orders, the height modifier (Backquote) share keys with special-weapon controls of a typical input map, so one press gives a formation or lifts the order point and also fires a special; the originals give such a key only the special. Let a pressed special-weapon control take its key from STA64's own actions (or move those defaults), and teach `KeyBindings::conflict` about input-map controls.
