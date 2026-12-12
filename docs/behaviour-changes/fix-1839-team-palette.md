# PR #1884: Diagnose numbered seats under the stock Armada II profile

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `mpColor##` | Sta2Classic | Numbered seats silently ignored | A diagnostic suggests checking the selected install and profile. Colours are unchanged. | Stock and hook lookup tables differ (static, #1839) |
