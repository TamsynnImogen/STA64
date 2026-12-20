# PR #2336: Content: load Armada I addon tech trees for Future Tense

Evidence grade: observed on Linux with mounted Future Tense data and a private tree placement control. Synthetic layer and provenance tests. No original-engine comparison.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| addon/*.tt | Armada I classic, including AssetVersion 10000 | stock tree could mask a mod | rank by layer, then XML, addon TT, stock TT and root TT | keep the authored build roster available without copying files |
| TT include and diagnostic lookup | same | skipped the addon | resolve copies in the same priority order | report the source used by the reader |
