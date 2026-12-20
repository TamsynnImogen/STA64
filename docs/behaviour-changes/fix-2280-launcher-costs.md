# PR #2301: Content: resolve conflicting A2FO launcher costs after inheritance

Evidence grade: read from A2FOExtensions source and checked with synthetic tests. No original-engine measurement.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| ammunition costs | A2 family | simultaneous debit | conflicting positive costs ignored | only one store can register per launcher |
