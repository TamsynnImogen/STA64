# Forcing other builds' files; test code out of the sim fingerprint (#2017)

## Follow-ups

- [ ] Sim fingerprint (#2017): the resync offer compares the snapshot format number only, so peers on two development builds fail the snapshot load with "different development build" instead of at the offer. Compare `SIM_FINGERPRINT` there too (NET); the lobby handshake already refuses them for local builds.
- [ ] Sim fingerprint (#2017): other `#[cfg(test)]` items (a struct field, a statement, a helper function outside a test module) still count in the fingerprint; cutting them needs a parser.
- [ ] Sim fingerprint (#2017): `sta-bench --allow-other-build` does not pass the switch to the `sta64` processes it starts (tier 2, sessions, perf); set `STA64_ALLOW_OTHER_BUILD=1` in the environment for those.
- [ ] Sim fingerprint (#2017): the in-game load list has no developer setting to force another build's save; start `sta64 --allow-other-build` instead.
