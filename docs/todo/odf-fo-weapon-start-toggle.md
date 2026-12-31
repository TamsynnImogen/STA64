# Fleet Operations replace and linked weapons start toggled on (isToggledOn), PR #2074

## Follow-ups

- [ ] `[FO Roots]` A utility weapon (`classLabel = "UtilityWeapon"`) for which a mod sets `special` gets no button in STA64; the original gives it one, lit when `isToggledOn` is set (read from the hooks, static; #1958).
- [x] `linkWeapon` (utility weapon, absent: none): read by the hooks, but no code that uses it was found (read from the hooks, static); STA64 ignores it (#2021). (accepted: linkWeapon read by hooks but no consumer found)
