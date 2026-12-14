# Replay and snapshot formats frozen until alpha (#2016)

## Follow-ups

- [ ] Formats frozen until alpha (#2016): restore per-change format numbers at the first alpha (`DEV_FORMAT` in `sta_sim::replay` and `sta_sim::snapshot`), and decide then whether released builds still refuse each other's files by `SIM_FINGERPRINT` or only by number.
- [ ] Formats frozen until alpha (#2016): the fingerprint covers the sources of `sta_core`, `sta_content` and `sta_sim` only. A dependency update (`Cargo.lock`, for example `postcard`) or a sim-affecting change in another crate does not move it; such a change still needs a format thought.
- [ ] Formats frozen until alpha (#2016): the network handshake and the resync offer still compare the snapshot format number only; peers of two development builds now fail the snapshot load with "different development build" instead of at the handshake. Compare `SIM_FINGERPRINT` in the handshake (NET).
