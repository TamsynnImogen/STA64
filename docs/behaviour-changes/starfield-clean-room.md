# PR #1891: Starfield defaults and tests use STA64's own values

Evidence grade: not measured (STA64's own round values, grade N).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| star sizing defaults (`MAX_SIZE`, `SIZE_VARIATION`, `MAX_DISTANCE`, `DISTANCE_VARIATION` when `ART_CFG.h` lacks them) | Remaster look, any profile without those keys | the stock values | STA64's own round values: size 60, variation 30, distance 32000, variation 8000 | clean-room rule (ADR 0003): stock values are not committed. Stars drawn by the Remaster look (a stand-in look) change slightly in size and distance. Profiles whose `ART_CFG.h` has the keys read them as before and are unchanged. |
| star size and shell of a Stock-look layer no `ART_CFG.h` detail row gives | Stock look, any profile whose files lack those rows | size 100, variation 50, distance 15000, variation 5000 (#1888) | the same single set as above (`OWN_STAR_SIZING`): size 60, variation 30, distance 32000, variation 8000 | one consistent STA64 set instead of two; such stars are smaller and farther, inside every camera's far plane. Files that give the rows are unchanged. |
