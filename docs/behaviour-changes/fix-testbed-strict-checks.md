# PR #1911: Fail testbed staging on missing assets and content warnings

| key / rule | profiles | before (STA64) | after | why |
| --- | --- | --- | --- | --- |
| Testbed build acceptance | Native testbed | Missing references or warnings could still pass | Both loose and packed checks require strict success | A missing-sounds negative control previously returned success |
