# Roots keys: special-weapon buttons placed as in the original (PR #2179)

## Needs your check

- [?] Roots engagement range: what the original does when every weapon of a craft holds the range-skip `buttonSlot` is not traced; STA64 gives such a craft no attack range, as an unarmed one. An earlier note (an author's remark, not read from the executable) said the first weapon is never skipped; STA64 skips it too until that is traced.

## Follow-ups

- [ ] Roots engagement range: add a Fo4 test that reads the range-skip `buttonSlot` through a parsed weapon ODF (the current test sets `status_match` by hand).

- [ ] Special-weapon buttons, selection: the Armada II family engine unites the special lists of the selected units; STA64 still keeps only the specials every selected unit has at the same sim slot. (fix: The palette shows the union of the selected units' special-weapon lists; read from the executable, static)
- [ ] Special-weapon buttons, possible gate: the engine lists a special only when the weapon is possible for the craft; STA64 places every special it knows, so an impossible one can take a list place. Trace what makes a weapon possible first.
- [ ] Special-weapon buttons, same mode: a weapon whose mode is already in the list only updates that entry's enabled state; STA64 gives each special weapon its own entry. What counts as the same mode is not traced.
- [ ] `toggle` by key (P6-c, after the self-destruct bench answer #1772): replace the class list in `crates/sta_sim/src/specials/a2.rs` with the weapon's `toggle` value; a `needTarget` toggle re-fires at a new target.
- [ ] Fleet Operations effect bar (P6-d): effect icons for granted weapons and `showAsEffectIcon`, red when `hasNegativeEffectOnOwner`, hidden when `showEffectIcon = 0`; Fo3, FleetOps4 and Fo4 only.
- [ ] Choice dialog contents (P6-e): fill the dialog from the special-weapon list (`commands::special_list`, first five in place order) instead of the replace specials without a target; Fo3 opens it once per craft.
- [ ] Utility-weapon button with `isToggledOn` (P6-f, #2021).
- [ ] `status_match` (preserve status on upgrade, `crates/sta_content/src/weapon.rs`) reads an absent `buttonSlot` as 0; in the Armada II family it is 1, so an explicit 1 and an absent key should compare equal there.
