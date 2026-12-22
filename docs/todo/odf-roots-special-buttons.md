# Roots keys: special-weapon buttons placed as in the original (PR #2179)

## Needs your check

- [?] Roots engagement range: what the original does when every weapon of a craft holds the range-skip `buttonSlot` is not traced; STA64 gives such a craft no attack range, as an unarmed one. An earlier note (an author's remark, not read from the executable) said the first weapon is never skipped; STA64 skips it too until that is traced.

## Follow-ups

- [ ] Roots engagement range: add a Fo4 test that reads the range-skip `buttonSlot` through a parsed weapon ODF (the current test sets `status_match` by hand).

- [x] Special-weapon buttons, selection: the palette unites the selected craft's special-weapon lists and a press orders every craft with a weapon of the button's mode (`commands::palette_specials`, `special_givers`; PR on branch `wp/odf-roots-palette-union`).
- [x] Special-weapon buttons, possible gate: the engine lists a special only when the weapon is possible for the craft; STA64 places every special it knows, so an impossible one can take a list place. (build-ready: A2, FO 3.x: possible means listed in the team's tech tree and not switched off by a disabled entry or one it depends on; research does not enter, an unresearched special shows greyed. FO 4, Roots: the hook's own tree item flag. A weapon granted at run time skips the check (executable and hooks, static)) (done in odf/button-slot-gate: `commands::possible`, `TechTree::possible`; Fleet Operations 4 and Roots hide only a listed, not buildable item, see docs/todo/odf-button-slot-gate.md)
- [x] Special-weapon buttons, same mode: weapon class and ordnance, and in the Fleet Operations builds the `buttonSlot` value (`commands::same_mode`). The weapon family with its own test in the hooks is a follow-up in docs/todo/odf-roots-palette-union.md.
- [x] `toggle` by key (P6-c): the switch-off in `crates/sta_sim/src/specials/a2.rs` reads the weapon's `toggle` value; a self-destruct countdown is still cancelled by a second order (measured, #1772). The `needTarget` re-fire is a follow-up in docs/todo/odf-roots-g3-specials.md.
- [ ] Fleet Operations effect bar (P6-d): effect icons for granted weapons and `showAsEffectIcon`, red when `hasNegativeEffectOnOwner`, hidden when `showEffectIcon = 0`; Fo3, FleetOps4 and Fo4 only.
- [x] Choice dialog contents (P6-e): the dialog holds the special-weapon list (`commands::special_list`, first ones in place order). Fo3's open-once rule is a follow-up in docs/todo/odf-roots-g3-specials.md.
- [ ] Utility-weapon button with `isToggledOn` (P6-f, #2021).
- [x] `status_match` (preserve status on upgrade, `crates/sta_content/src/weapon.rs`) reads an absent `buttonSlot` as 1, the root template's value.
