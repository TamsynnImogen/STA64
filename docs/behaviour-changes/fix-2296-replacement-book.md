# PR #2350: Campaigns: load standalone selector catalogues independently

Evidence grade: guide pp. 592–593, A2FOMissionSelector README at 7eaa2c7, synthetic runner and Linux testbed. Legacy visual comparison pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| catalogMode=ini with only custom campaigns | Armada II shell including Fleet Ops, Roots and Native | read the stock table, maps and scripts before replacing them | read only the independent campaign tree | avoid spurious warnings and discarded mission loads |
