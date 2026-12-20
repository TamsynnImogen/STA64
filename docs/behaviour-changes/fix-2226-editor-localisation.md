# PR #2262: Editor: resolve object captions through the mounted HUD string table

Evidence grade: Not measured on the original. Synthetic translated caption and custom-name test.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Editor object captions | All | raw keys or ODF identifiers | HUD lookup with identity fallback | keep display names separate from saved identifiers |
