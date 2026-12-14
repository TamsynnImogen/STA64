# PR #1988: Check Combat audio supplied by the client when staging the Native Testbed

Evidence grade: measured in STA64 with loose and packed Testbed content. Playback on an audio device was not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Testbed strict sound check | Native Testbed and its children | Removing the engagement cue left all 190 ODF references resolved and staging passed. | Both engagement alerts and both impact sounds must decode to nonempty audio through the mounted layers. | The client requests these cues directly. No ODF reference requires their presence. |
