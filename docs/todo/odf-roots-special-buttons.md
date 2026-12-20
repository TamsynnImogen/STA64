# Roots keys: special-weapon buttons placed as in the original (PR #2179)

## Needs your check

- [?] Roots engagement range: what the original does when every weapon of a craft holds the range-skip `buttonSlot` is not traced; STA64 gives such a craft no attack range, as an unarmed one. An earlier note (an author's remark, not read from the executable) said the first weapon is never skipped; STA64 skips it too until that is traced.

## Follow-ups

- [ ] Roots engagement range: add a Fo4 test that reads the range-skip `buttonSlot` through a parsed weapon ODF (the current test sets `status_match` by hand).

- [ ] Special-weapon buttons, selection: the Armada II family engine unites the special lists of the selected units; STA64 still keeps only the specials every selected unit has at the same sim slot. (fix: The palette shows the union of the selected units' special-weapon lists; read from the executable, static)
- [ ] Special-weapon buttons, possible gate: the engine lists a special only when the weapon is possible for the craft; STA64 places every special it knows, so an impossible one can take a list place. (build-ready: A2, FO 3.x, FO 4, Roots: a weapon gets a list place only when its `special` key is set, its `buttonSlot` is above zero and it is possible: a per-weapon override is set, or the weapon class's project is available in the owner's tech tree; the button is enabled when the weapon may attack (executable, static; the Roots engine and the hooks leave it unchanged))
- [ ] Special-weapon buttons, same mode: a weapon whose mode is already in the list only updates that entry's enabled state; STA64 gives each special weapon its own entry. The engine's test compares the weapon class and its ordnance; whether the Fleet Operations hooks override it for their classes (several ordnance-less replace weapons on one unit each keep a button there) is not traced. (build-ready: stock Armada II: same weapon class type and same ordnance class (or both none). FO 3.x, FO 4, Roots: the hooks patch the engine's test itself to also compare `buttonSlot`, so ordnance-less weapons on different slots stay apart; the ranged object affector keeps its own test (executable and hooks, static). Whether the hooks' own weapon classes inherit the patched test is not read: their tables are built at run time)
- [x] `toggle` by key (P6-c): the switch-off in `crates/sta_sim/src/specials/a2.rs` reads the weapon's `toggle` value; a self-destruct countdown is still cancelled by a second order (measured, #1772). The `needTarget` re-fire is a follow-up in docs/todo/odf-roots-g3-specials.md.
- [ ] Fleet Operations effect bar (P6-d): effect icons for granted weapons and `showAsEffectIcon`, red when `hasNegativeEffectOnOwner`, hidden when `showEffectIcon = 0`; Fo3, FleetOps4 and Fo4 only.
- [x] Choice dialog contents (P6-e): the dialog holds the special-weapon list (`commands::special_list`, first ones in place order). Fo3's open-once rule is a follow-up in docs/todo/odf-roots-g3-specials.md.
- [ ] Utility-weapon button with `isToggledOn` (P6-f, #2021).
- [x] `status_match` (preserve status on upgrade, `crates/sta_content/src/weapon.rs`) reads an absent `buttonSlot` as 1, the root template's value.
