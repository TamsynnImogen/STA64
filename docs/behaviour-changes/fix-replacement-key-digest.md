# PR #2077: Match replacement content hashes to each profile’s admission keys

Evidence grade: static hook readers and STA64's existing replacement admission rules, with synthetic ODF regression tests.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `ignoreTechtree` | FO3 | Changing the unused flag changed the current digest | Only the fleet-cap key of this pair contributes | 3.x has no tech bypass reader |
| `replacementIgnoreFleetCap` | FO4, Roots | Changing the unused flag changed the current digest | Only the tech key of this pair contributes | These hooks use the combined tech and capacity check |
