# PR #2027: Forward explicit other-build permission to STA64 bench children

Evidence grade: measured in STA64 with a stand-in child process. No original game runs.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Development file override | All STA64 bench launches | The bench parsed the explicit flag locally but new client processes lost it | Forward the choice only to the new STA64 child, including through the priority wrapper | Keep normal builds strict while allowing an explicitly requested development comparison |
