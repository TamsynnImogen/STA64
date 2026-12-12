# PR #1874: Panel buttons draw their normal state tinted by colorNormal

Evidence grade for rows 1 and 2: measured (bench), stock Armada II. Row 3: not measured (INTERIM).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| panel button normal face | A2 look | the plain art | art times `colorNormal` | measured: normal is darker than the art, by the ODF colour |
| panel button hover face | A2 look | art times `colorMouseOver / colorNormal` | art times `colorMouseOver` | measured: hover ratios match the ODF colours' ratio |
| panel button pressed face | A2 look | art times `colorPressed / colorNormal` | art times `colorPressed` | follows the measured states; pressed not measured |
