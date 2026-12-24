# Mod asset provenance and profile diagnostics (#2213, PR #2235)

## Needs your check
- [?] #2213: a tester runs `--where` on each asset that looks wrong in the two batch-002 mods and reports the `Profile:` line; each symptom is then fixed or moved to the issue owning its cause.
- [?] Picking a Native mod in the front end after a stock base install (and back) switches between the Refit and Stock looks without a restart.

## Follow-ups
- [x] #2213: in the original it does (read from the hooks, static; the number never picks rules). STA64 does the same when no mod in the chain states a number or a profile and the host's base `Data/info.ini` says Roots by number or name; the case where a mod replaced that file is open in `fix-roots-host-profile.md` (#2626). Was: establish whether a mod that states no `AssetVersion` under a Roots host runs the Roots rules in the original (STA64 takes the profile from the nearest layer that states one, the host's `Data` included; not measured).
