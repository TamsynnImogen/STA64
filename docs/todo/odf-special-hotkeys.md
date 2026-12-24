# Special-weapon hotkeys from the input map (PR #2513)

## Needs your check

- [?] Roots and stock Armada II: select two ships that carry a special with a `wc_` block in the install's input map. Press its key with the cursor over empty space, over an enemy ship and over one of the two selected ships; an aimed special should start its pick, fire at the enemy at once, and fire only from the other ship at the hovered one. A special that needs no target should do nothing with an enemy under the cursor.

## Follow-ups

- [x] An aimed special whose weapon has no palette button (no `special`, `buttonSlot` of zero, not possible yet) starts that weapon's own target pick when its key is pressed over empty space (`TargetMode::WeaponPick`; input map leftovers PR).
- [ ] INTERIM: the hotkey's show test takes absent `targetEnemyCraft`, `targetEnemyBuildings`, `targetAlliedCraft` and `targetAlliedBuildings` keys as the generic fire test does (enemy keys on, allied off); the defaults the show test itself reads are not traced.
- [ ] The hotkey's button state "requirements unmet" (the multi-weapon requirement) is not modelled: a press switches on whenever no giver has the weapon on.
- [ ] Special-weapon hotkeys work where the stock HUD loaded the install's command data (the input map is read with it); STA64's own HUD look reads no input map.
- [ ] STA64 counts a planet as no craft in the hotkey's show test (its own reading of the original's craft test).
- [ ] The build-hotkey controls (`bc_` labels, an item's ODF name after the prefix) are not read; STA64 takes build keys from `hotkeyLabel` only.
- [ ] The popup palette mode (opened at the cursor, the hovered unit left out of the merge and taken as the target) is not modelled; STA64's palette is the fixed panel. In the original it is a player option, off by default in Roots.
- [x] Key collisions: a special-weapon control's key (its plain keys, not the modifiers) no longer also sets a formation or lifts the order point while the control's chord is pressed or held (Armada II family; `input_map::SpecialControls`).
- [ ] The key-binding screen (`KeyBindings::conflict`) does not know the install's input map, so it does not report a STA64 key that a special-weapon control also uses; the map is read only in a match.
- [ ] Test the order-height key path: with a `wc_` control holding the height key, `where_point` does not lift the order point (only `SpecialControls::holds_key` is tested; review of #2513).
