# Forcing other builds' files; test code out of the sim fingerprint (#2017)

## Follow-ups

- [ ] Sim fingerprint (#2017): the resync offer compares the snapshot format number only, so peers on two development builds fail the snapshot load with "different development build" instead of at the offer. Compare `SIM_FINGERPRINT` there too (NET); the lobby handshake already refuses them for local builds.
- [x] Sim fingerprint (#2017): other `#[cfg(test)]` items (a struct field, a statement, a helper function outside a test module) still count in the fingerprint; cutting them needs a parser. (accepted: Remaining cfg(test) items still count in fingerprint; known limitation)
- [x] Sim fingerprint (#2017): `sta-bench --allow-other-build` passes the explicit opt-in to new STA64 children for tier 2, sessions, performance runs and paired frames.
- [x] Sim fingerprint (#2017): the in-game load list has no developer setting to force another build's save; start `sta64 --allow-other-build` instead. (accepted: No dev setting to force another build save; flag exists)
