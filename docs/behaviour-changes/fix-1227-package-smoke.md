# PR #1833: Limit release documentation to the tester guides

Evidence grade: measured with synthetic staging directories on Linux.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Desktop release guides | All | Any Markdown file in the guide directory shipped, even if expected guides were missing. | Packaging copies each expected guide explicitly and fails on a missing one. | Keep local notes private and include the diagnostic and reporting instructions. |
