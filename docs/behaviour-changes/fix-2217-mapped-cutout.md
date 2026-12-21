# PR #2414: Rendering: preserve SOD hull coverage with A2FOExtensions bump maps

Evidence grade: guide, extension documentation, existing static research and STA64 Vulkan captures. Original host comparison pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| SOD threshold with extension bump lighting | A2 family with configured relief, Stock and Refit | Cut low alpha even on the mapped bump path | Retain hull coverage when the declared extension map resolves and tangents are usable | Guide pp. 49, 57 and 511, A2FONebulaRenderer slot 1 convention and the native bump exception recorded in #2128 |
