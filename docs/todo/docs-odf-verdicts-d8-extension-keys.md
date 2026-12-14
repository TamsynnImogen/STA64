# ODF key verdicts per game: extension-only keys (slice D8)

Verdicts are from the static re-audit (executables and hooks, read as static strings; "derived" where the routine is unchanged in that engine). Support statuses were checked against the code on `main`. Code was not changed. Whether Roots loads A2FOExtensions is unconfirmed: no extension binary ships in its install, and no Roots binary has a string for these keys.

- [ ] Ungated extension features that act in stock profiles (must-stops on #1763, all dormant, no shipped data sets them): custom firing arcs and their preview colours (`fireArc*`), the ammunition and resupply keys and their HUD rows, the turret family, the render keys `alwaysShowShields`, `factionTextureSuffix`, `damageDecalPreview`, `emissiveWarp`, the pod keys `upgradePodMaximumTier` and `tier#BuildItem#`, and the sheet-only HUD colours and rectangles. Decide per feature: gate behind the extension module selection, or record that the feature is on by design (Cedric, 2026-12-11: what exists stays).
- [ ] Gated as intended, no action: weapon damage controls, directional shields, `activateOnTeamChange`, module technology entries, the `SHOWMETHEMONEY_*` entries.
- [ ] `weaponIconColor` (Roots): the executable loads it, no consumer was found; trace it, and the weapon icon colour rule for passive weapons.
- [ ] `infoSingleCaptainTextArea`: stock shows planet population there; STA64 shows the captain row and the rig job. Where the original draws the rig job text was not traced (bench question).
- [ ] `DefaultGameSpeed`, `SettingsDirectory`: parsed into the mod record, nothing applies them; ignored in every profile.
