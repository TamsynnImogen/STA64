# PR #2363: AI: preserve first directives in mounted AIP plans and headers

Evidence grade: Guide pp. 92–96, Artificial Intelligence, for plan structure. Encoding follows the STA64 legacy decoder and synthetic tests. Original signature handling is unverified.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Instant-action AIP and included header text | A1, A2, FO3, FleetOps4, Roots | UTF-8 signatures hid initial directives and invalid UTF-8 lost legacy characters | decode each file as UTF-8 without its signature or fall back to Windows-1252 | preserve includes, constants and their effect on build admission |
