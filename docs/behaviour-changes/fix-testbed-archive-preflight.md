# PR #2073: Require complete Testbed archives during bundling and launch

Evidence grade: reproduced on Linux with a private Testbed extraction and tested with synthetic Linux and Windows package layouts.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Closed alpha packaging | Native Testbed | A partial staging tree could be packaged, including unrelated files | Require all eight nonempty archive and metadata pairs before replacing output, then copy only those files | A missing child can still inherit the parent's maps |
| Group launcher | Native Testbed | Launch continued with an incomplete group | Check the base and selected group for missing or empty files first | Tell testers to re-extract incomplete installations |
