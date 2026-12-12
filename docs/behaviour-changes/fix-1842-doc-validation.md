# PR #1851: Cross-platform documentation checks

Evidence grade: synthetic filenames, raw-byte tests, Git attributes and a local Linux handbook build. No game changes.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Documentation inputs | Contributors | Ambiguous names and CRLF could pass. | Check portable names, branch and file collisions, and LF for reference TOMLs and fragments. | Avoid checkout and merge errors across systems. |
