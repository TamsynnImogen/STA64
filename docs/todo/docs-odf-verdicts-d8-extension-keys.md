# ODF key verdicts per game: extension-only keys (slice D8)

Verdicts are from the static re-audit (executables and hooks, read as static strings; "derived" where the routine is unchanged in that engine). Support statuses were checked against the code on `main`. Code was not changed. Whether Roots loads A2FOExtensions is unconfirmed: no extension binary ships in its install, and no Roots binary has a string for these keys.

- [ ] Cedric to confirm: extension keys stay active in stock profiles when a mod sets them (list in #1763 comment).
- [x] Gated as intended, no action: weapon damage controls, directional shields, `activateOnTeamChange`, module technology entries, the `SHOWMETHEMONEY_*` entries. (accepted: gated as intended no action)
- [ ] `weaponIconColor` (Roots): the executable loads it, no consumer was found, so the Roots cell is ungraded; trace it, and the weapon icon colour rule for passive weapons.
- [ ] `infoSingleCaptainTextArea`: stock shows planet population there; STA64 shows the captain row and the rig job. Where the original draws the rig job text was not traced (bench question).
- [x] `DefaultGameSpeed`, `SettingsDirectory`: parsed into the mod record, nothing applies them; ignored in every profile. (accepted: parsed but unused mod keys; ignored in every profile)
- [ ] The string census (C0) settles any cell still open; re-check the `ignored` cells of this slice against it.
- [ ] `upgradePodMaximumTier`: STA64 applies a fixed default cap when the key is absent; check that no stock upgrade pod in any target game goes above that cap, else the default changes stock play.
