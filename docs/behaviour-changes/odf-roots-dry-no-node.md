# PR #2142: Roots freighters with no node left keep their load or dock at their remembered station

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A loaded freighter finds no node to pick: its node ran dry (or is otherwise no longer valid), or it was told to mine without a node and none is left | Fo4 | Took the cargo to the nearest own station that takes it | Stops where it is; the load stays aboard until a later order (executable, static) | Roots' replacement mining step looks for a station there only for a freighter that remembers one from a Mine order aimed at a station; STA64 gives no such order, so no freighter remembers one |
