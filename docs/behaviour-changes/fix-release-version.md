# PR #2824: One source for the version STA64 shows and checks

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Version in the log and save headers, captures, the version cheat, the map and model viewers and the multiplayer handshake | all | 0.1.0 in every release | the release's version, e.g. 1.0.3-alpha; a development build shows the newest release with `+dev` | the number of the STA64 crates was used instead of the release |
| Manifest `engine` (ADR 0004 D4) | all | compared with 0.1.0, so a mod that asked for `>=1.0` was refused | compared with the release version, an alpha or beta counting as its release; a requirement 0.1.0 met is still met | players and modders only know the release version |
| Manifest `engine` without an operator | all | `1.0` ended before 2.0, as for a dependency | `1.0` is the oldest version that works; a written range or `^` keeps its end | a mod must not be refused by a newer STA64 it did not rule out |
| `--version` | all | unknown argument | prints version and commit, then exits | bug reports |
