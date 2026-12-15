# Fleet Operations replace and linked weapons start toggled on (isToggledOn), PR #2074

## Follow-ups

- [ ] `isToggledOn`: STA64 shows no special button for the Fleet Operations utility weapon (`classLabel = "UtilityWeapon"`), so a utility weapon that starts toggled on shows nothing yet; when it gets a button, the button reads `starts_toggled_on` as the replacement weapon's does (#2021).
- [ ] `isToggledOn`: the originals show a separate "partly on" button state when only some selected units have the weapon on; STA64 lights the button when any selected unit has it (#2021).
- [x] `linkWeapon` (utility weapon, absent: none): read by the hooks, but no code that uses it was found (read from the hooks, static); STA64 ignores it (#2021). (accepted: linkWeapon read by hooks but no consumer found)
