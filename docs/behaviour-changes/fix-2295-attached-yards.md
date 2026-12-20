# PR #2346: Production: attach research shipyards and select the live complex

Evidence grade: guide p. 564, A2FOExtensions 7eaa2c7, synthetic tests and a staged Fleet Operations content check on Linux. Original-engine playtest pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shipyard on a research socket | FO3, FO4, Roots, Native | only ordinary pods acquired links | each dock occupies its own valid socket and keeps a production queue | selection and capture require a real owner-scoped relation |
| selectPodsTogether | same | ignored | literal 1 selects the complex on a click and toggles it with Shift, capped atomically at 30 or the lower configured maximum | respect the actual attachment list and leave ordinary selection alone when absent |
