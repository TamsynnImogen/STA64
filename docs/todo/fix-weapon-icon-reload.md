# Reload on the weapon pictures of a selected ship (#2876)

## Needs your check

- [?] Fleet Operations 3.x and 4: select a ship with too small a crew while it fires. The pictures of weapons that are not of class `cannonimp` flash yellow while the wait is longer than `shotDelay` (read from the hooks, static; Roots, where they look ready, is not measured for this case either).
- [?] The Fleet Operations family: switch a special weapon on. Its picture flashes light, taking turns with its normal colour (read from the hooks, static; that the byte the hooks test means "switched on" is inferred).
