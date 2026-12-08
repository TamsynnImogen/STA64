# Performance and stability checklist

Record build, OS, CPU, GPU, RAM, VRAM, driver, renderer, display resolution, frame cap, map, seed, AI settings and active mods. Run each case three times with the same setup, record the warmup and sampling windows, and record a cold and warm start separately. Keep the same camera route, game speed and measurement tools across repeat runs. Use [the result template](README.md#checklists-and-recording-results).

| ID | Workload | What to record | Status |
|---|---|---|---|
| P-01 | Small 1v1, medium 2v2, large 5v5 where lobby capacity permits | Load time, mean FPS, frame-time p50/p95/p99 in milliseconds, simulation tick mean/p95, CPU/GPU utilisation and RAM/VRAM. If 5v5 is unavailable, record the supported maximum and mark 5v5 NA. | NT |
| P-02 | Late-game fleets and station-heavy map | Sample with bases and combat in view. Record entity/seat count, stutters and the same metrics as P-01. | NT |
| P-03 | Nebula- and asteroid-heavy map | Use the same camera sweep in Stock and Refit. Record frame-time and GPU changes at 1920×1080 and an ultrawide size if supported. | NT |
| P-04 | Extended match with several active AIs | Sample memory and frame times at start, 15, 30 and 60 minutes. Record whether growth settles and when gameplay becomes unresponsive. | NT |
| P-05 | Ten launches and exits within one engine process | Record load-to-control time and RAM/VRAM on each return to the menu. Try changing maps and factions after several launches. | NT |
| P-06 | Clean extraction per OS | Record archive and executable byte sizes, checksum result, missing runtime files, first launch time and ability to launch a match. | NT |

Record unavailable counters as NT. For a developer-run measurement, use the repository's frame log and simulation tick tools. UTC timestamps and a capture help tie an unusually slow sample to the game state. [Testbench documentation](https://github.com/TamsynnImogen/STA64/blob/main/docs/TESTBENCH.md)
