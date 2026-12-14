# PR #2000: Keep large Fleet Operations rule differences readable during the handshake

Evidence grade: measured on STA64 with installed content and synthetic in-process peers. No original-engine behaviour inferred.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Mismatched rules diagnostic list | All six | Up to 64 frames of 256 entries, so a 21,007-entry selection could not send its list | Up to 96 frames of 256 entries, still bounded per peer | Permit the measured 83-part list and report the first differing rule |
