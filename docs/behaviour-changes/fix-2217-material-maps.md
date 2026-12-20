# PR #2260: Render: honour the A2FOExtensions SOD bump suffix

Evidence grade: Read from data. Read from A2FOExtensions documentation and configuration, with synthetic pixel checks. Exact legacy lighting remains unmeasured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `A2FO_BUMP_SUFFIX` or `BumpTextureSuffix` | Stock and Refit SOD | derived heights ignored, Stock flat | explicit height first, else derived DDS/TGA, Stock relief only with valid suffix | A2FOExtensions convention |
