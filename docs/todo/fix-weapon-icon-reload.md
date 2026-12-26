# Reload on the weapon pictures of a selected ship (#2876)

## Needs your check

- [?] Fleet Operations 3.x and 4: select a ship with too small a crew while it fires. The pictures of weapons that are not of class `cannonimp` flash yellow while the wait is longer than `shotDelay` (read from the hooks, static; Roots, where they look ready, is not measured for this case either).
- [?] The Fleet Operations family: switch a special weapon on. Its picture flashes light, taking turns with its normal colour (read from the hooks, static; that the byte the hooks test means "switched on" is inferred).

## Follow-ups

- [ ] The Fleet Operations family leaves out the picture of a special weapon whose button the technology tree hides, tooltip included (read from the hooks, static). STA64 draws it grey.
- [ ] Point defence, ordnance defence and replacement weapons show no reload on their pictures: they keep their timers elsewhere, and what the originals show for them was not established (`ui/hud/stock/weapon_icons.rs`).
- [ ] A cannon with numbered delays that repeat from a later one shows its first pass up to there against the last delay (`WeaponWait`); the simulation does not keep which shot of the cycle came last.
- [ ] The commander choice names a weapon without `tooltip` by its file name (`ui/hud/avatar.rs`); whether the originals take its `wpnName` there, as on the ship's card, was not read.
- [ ] The three hooks can show the bright colour of the other weapon pictures at half strength while one weapon is singled out (read from the hooks, static). Resting the pointer on a picture does not do it (measured in Roots); what does is not known. STA64 dims none.
- [ ] The wait a `cannonimp` picture is measured against leaves out the drawn jitter and any reload modifier besides the crew's (`WeaponWait`). With a faster reload the picture starts partly full after a shot; with a slower one it stays empty at first.
