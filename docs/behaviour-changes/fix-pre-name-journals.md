# PR #1912: Keep format-35 journals in sync when named craft spawn

| key / rule | profiles | before (STA64) | after | why |
| --- | --- | --- | --- | --- |
| Name draws during older playback | All | A named spawn in a supported pre-repeat journal could consume a new random value | Replay and save continuation use the recorded era before spawning | #1904 introduced simulation name draws after journal 35 |
| possibleCraftNames and hero reuse | All | Peers could agree on content while drawing over different row counts | Hash the effective row count and whether a hero may reuse a row when there is a choice | The draw and row index affect simulation state. Captions do not. |
