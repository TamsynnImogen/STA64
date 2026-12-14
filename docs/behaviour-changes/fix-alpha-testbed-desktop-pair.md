# PR #1997: Include the maintenance helper in closed-alpha Testbed bundles

Evidence grade: measured on Linux with the staged Testbed stack. Windows archive inspection only.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Testbed desktop bundle | Native on Linux and Windows | The launcher ships only the engine | Require the adjacent platform helper and include both binaries in SHA256SUMS | Preserve supervision and offline reporting in the tester package |
| Bundle inputs | Native | Arbitrary version and engine basename | Require a filename-safe version and the launcher’s expected binary name | Prevent output path surprises and unusable bundles |
