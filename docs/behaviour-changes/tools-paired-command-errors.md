# PR #1922: [#1806] Fail paired runs when a game command or requested frame fails

| key / rule | profiles | before (STA64) | after | why |
| --- | --- | --- | --- | --- |
| Paired scene driver | A2 and Roots benchmark | Failed operations could appear in timing samples and missing shots could yield a partial comparison | Stop and identify failed operations or absent frames. Resolve relative shot paths from Refit. | Timing and image comparisons need successful input and capture. |
