# PR #1977: Preserve replay options before technology levels

Evidence grade: measured in STA64 with synthetic data.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Replay options in formats 20, 21 and 35 | All | Decoding could consume the start tag as a technology level. Continued journals wrote a field absent from the historical layout. | Read and write the original options, preserve diplomacy and start data, and default the level to zero. | Postcard fields are positional. |
