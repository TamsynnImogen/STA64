# PR #2013: Bench sessions run a private audio server; the original-game side mutes and shares the bench lock

Evidence grade: measured (on this machine, without launching a game: Refit's
`privaudio_selftest.py`).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `refit_side.py` volumes | original-game side (a2, roots) | the clone kept the player's volumes | every category muted (`--mute`, default all) | a session must stay silent even on its own null sink |
| `refit_side.py` Refit checkout | original-game side | `--refit` or `$REFIT_ROOT`, else refused | also `~/Projects/armada2-refit` by default; refused when it has no private audio server (`testbench/bench/privaudio.py`) | no original game is launched without its private audio server |
| `refit_side.py` bench lock | original-game side | exclusive; `STA64_BENCH_LOCK=1` read as a file name | shared, as `tools/agent-cargo --bench`; `STA64_BENCH_LOCK=1` means the parent holds it and none is taken | the exclusive lock waited forever under a parent holding it shared |
| `refit_side.py` game slots | original-game side | `./a2test` with the machine's Refit slot count (2 to 3) | `A2_SLOTS=1` unless set: paired runs start their games one at a time | the shared bench lock no longer limits how many games run; a bench run counts as one heavy job |
