# PR #2081: Keep the engine exit diagnosis when an update trial fails

Evidence grade: reproduced in the Linux supervisor with a synthetic engine, verified with real child processes and disposable signed test pairs.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Failed update trial | Desktop | A failure before confirmation could be labelled an interrupted session on recovery | Record the failed stage, observed exit and any panic diagnosis. Identify stops initiated by the helper | An exit observed by a running supervisor is useful evidence |
| Pending report recovery | Desktop | An opening reporter could delay the trial or immediate rollback | Defer recovery to the next ordinary launch. Manual and automated runs clear the prompt marker | Keep the restored game available |
| Engine spawn failure | Desktop | The session could be left with no exit record | Record a launch failure with an available numeric OS error and no invented exit status | Separate launch failure from an abandoned game |
