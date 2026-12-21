# PR #NNNN: ODF: ShieldSpecial models for remodulation, clairvoyant link and the shield bubbles

Evidence grade: read from the executables and the Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Shield remodulation bubble | A2, FO3, FO4, Roots | No shield effect while a remodulation's invulnerability runs. | The remodulation bubble shows on the target until the remodulation that started it ends; one started meanwhile shows none. FO profiles take the craft's `ShieldSpecial2`. | The original raises this shield-effect type from the remodulation's timed effect. |
| Clairvoyant link bubble | A2, FO3, FO4, Roots | No shield effect on a linked craft. | The link bubble shows on the target while the link runs; FO profiles take the craft's `ShieldSpecial4`. | The original raises this type from the link. |
| Reflector and gemini bubble models | FO3, FO4, Roots | Always the stock models. | The craft's own `ShieldSpecial1` (reflector) or `ShieldSpecial3` (gemini) when it has one. | The hooks read the craft's key for every shield-effect type. |
