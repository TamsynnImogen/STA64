# Effects per game (#1783)

## Needs your check

- [?] Bench (#2948): in a Fleet Operations game, the hit that empties a target's shields shows the hull impact explosion, and the impact explosion's size follows `explosionSizeFactor`.

## Follow-ups

- [ ] Fusing weapon (#1783): check that the ODF reader takes the unquoted strings the engine takes. (The formation is done: `fix/fusing-formation`.)
- [ ] Uni torpedo impact path and the other beam classes (`utribeam`, `pdlbeam`, `tractor_bm`, `holding_bm`): confirm they raise the impact explosions; `unibeam` team colour (dormant in the shipped configs).
- [ ] Armada I: ignore an authored `fireball` on planets and other non-craft classes (`sta_content/src/unit.rs` reads it for every unit). What A1 shows when a planet dies is not read.
