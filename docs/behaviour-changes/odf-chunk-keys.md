# PR #1963: Chunk count keys follow each game

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `explosionChunks` (unit class) | Fo3 | A class setting it to false threw no hull pieces when destroyed | Ignored: the pieces follow the Armada II rule as in stock Armada II (hooks and executables, static) | Only the Evolution and Roots hooks read the key; the Dominion War hook and engine have no string for it. FO 3.2.7 not measured |
