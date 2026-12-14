# PR #2016: Replay and snapshot formats frozen until alpha; other builds' files refused by fingerprint

Evidence grade: not measured (STA64's own file formats; no original-game behaviour involved).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Replay format number | all | Each sim-changing PR raised `replay::FORMAT_VERSION` (last 58); a replay of another format number was refused by number | Frozen at the development format 59 until the first alpha; a format-59 replay ends with the recording build's sim fingerprint, and a replay of another build is refused with "recorded by a different development build"; formats up to 58 keep their rules | Parallel PRs formed rebase chains over the number; pre-alpha, old files need not load |
| Snapshot format number | all | Each sim-changing PR raised `snapshot::FORMAT_VERSION` (last 127) | Frozen at the development format 128 until the first alpha, with the same fingerprint trailer and refusal ("saved by a different development build"); format 127 and the older loadable formats still load | As above |
| Save container | all | Container version 4; a save of another build was refused only when a format number or the seam revision differed | Container version 5: the prefix carries the sim fingerprint, and the load list refuses a save of another development build with that reason | The frozen format numbers no longer tell builds apart |
