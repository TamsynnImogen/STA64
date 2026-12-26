# A build in progress fills a fleet cap in the build menu and for AI players (PR #2851)

## Needs your check

- [?] Bench, Dominion War: whether a job that waits in a yard's queue behind another already counts towards a fleet cap, or only the one being built. STA64 counts only the started job where a job pays as it starts; the hook's use of `countConstructions` is read from the executable (static), what its count includes was not traced.
