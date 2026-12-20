# PR #2315: HUD: resolve ammunition captions through the mounted game table

Evidence grade: read from the STA64 mounted string table and an AE 1.6 capture. No original-engine measurement.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| magazine label, ready and waiting text | stock panel with ammunition stores | only STA64 captions | mounted game text first, then existing fallbacks | show the mod's own translation |
| ammunition tint | same panels | background painted behind labels and icons | tint foregrounds and actual bar fills only | keep captions readable |
| magazine caption width | same panels | amount could clip after a long label | scale only overflowing lines to fit the authored area | retain the amount and caption |
