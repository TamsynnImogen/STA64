# Chunk count keys (PR #1963)

## Needs your check

- [x] `explosionChunks` in Fleet Operations 3.x: the verdict is from the Dominion War install; confirm FO 3.2.7's hook has no such key either (static string check or bench, #1772). (no effect in FO3; ignored there: The Fleet Operations 3.x install the verdict came from is itself version 3.2.7 (its readme names that release as current), and neither its hook, its engine nor its launcher contains the `explosionChunks` string; the key has no effect under Fo3; read from data)

## Follow-ups

- [x] `constructionChunks`: the originals reveal a building by a face limit after a fixed initial delay, not in spatial chunks (static); STA64 still draws its own chunk reveal with a default count in every profile. The face order of the original's limit is not traced; fix and mod opt-in tracked in #1960.
