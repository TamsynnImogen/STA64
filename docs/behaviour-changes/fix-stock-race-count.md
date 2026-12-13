# PR #1913: Use the stock zero default for a missing race count

| key / rule | profiles | before (STA64) | after | why |
| --- | --- | --- | --- | --- |
| numberOfRaces absent after inheritance | Sta1Classic and Sta2Classic | Inferred a list from numbered keys | Loads zero races | Both stock loaders initialise the count to zero (read from the executables, static). |
