# ODF key verdicts per game: extension-only keys (slice D8)

Verdicts are from the static re-audit (executables and hooks, read as static strings; "derived" where the routine is unchanged in that engine). Support statuses were checked against the code on `main`. Code was not changed. Whether Roots loads A2FOExtensions is unconfirmed: no extension binary ships in its install, and no Roots binary has a string for these keys.

- [x] Gated as intended, no action: weapon damage controls, directional shields, `activateOnTeamChange`, module technology entries, the `SHOWMETHEMONEY_*` entries. (accepted: gated as intended no action)
- [x] `DefaultGameSpeed`, `SettingsDirectory`: parsed into the mod record, nothing applies them; ignored in every profile. (accepted: parsed but unused mod keys; ignored in every profile)
- [ ] `upgradePodMaximumTier`: STA64 applies a fixed default cap when the key is absent; check that no stock upgrade pod in any target game goes above that cap, else the default changes stock play.
