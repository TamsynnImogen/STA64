# Freighters and traders never wait for ever (fix/freighters-never-wait)

## Follow-ups

- [ ] Stock Armada II, Fleet Operations 3.x and Evolution: whether freighters and trade ships plan a way through gates when their team's travel switch is on was not read; STA64 sends them the long way (`freight_uses_gates` in `wormholes.rs`).
- [ ] Armada I: whether a freighter passes over a derelict, decommissioned or taken-over station is inferred from Armada II (`stations_closed_to_freight` in `economy/dock.rs`).
- [ ] Visiting traders: whether the original keeps the surplus rule while a mission has switched trading off was not read; STA64 applies it only while they may trade (`ferengi.rs`).
