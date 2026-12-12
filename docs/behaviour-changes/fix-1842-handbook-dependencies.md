# PR #1859: Keep the repository path check usable after a handbook build

Evidence grade: reproduced in the workspace after installing handbook dependencies. No game rule changes.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Machine path scan | Development tools | Local npm packages could fail the workspace tests. | Exclude the handbook's ignored dependency directory. | Third-party examples are outside the repository. Handbook sources, scripts and lockfile remain checked. |
