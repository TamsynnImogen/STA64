# Special-weapon hotkeys from the input map (PR #2513)

## Follow-ups

- [x] An aimed special whose weapon has no palette button (no `special`, `buttonSlot` of zero, not possible yet) starts that weapon's own target pick when its key is pressed over empty space (`TargetMode::WeaponPick`; input map leftovers PR).
- [ ] INTERIM: the hotkey's show test takes absent `targetEnemyCraft`, `targetEnemyBuildings`, `targetAlliedCraft` and `targetAlliedBuildings` keys as the generic fire test does (enemy keys on, allied off); the defaults the show test itself reads are not traced.
- [x] The build-hotkey controls (`bc_` labels, an item's ODF name after the prefix) are the build keys (`ui::hud::build_hotkeys`).
- [ ] The popup palette mode (opened at the cursor, the hovered unit left out of the merge and taken as the target) is not modelled; STA64's palette is the fixed panel. In the original it is a player option, off by default in Roots.
- [x] Key collisions: a special-weapon control's key (its plain keys, not the modifiers) no longer also sets a formation or lifts the order point while the control's chord is pressed or held (Armada II family; `input_map::SpecialControls`).
- [ ] The key-binding screen (`KeyBindings::conflict`) does not know the install's input map, so it does not report a STA64 key that a special-weapon control also uses; the map is read only in a match.
- [ ] Test the order-height key path: with a `wc_` control holding the height key, `where_point` does not lift the order point (only `SpecialControls::holds_key` is tested; review of #2513).
