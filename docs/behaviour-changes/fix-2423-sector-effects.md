# PR #2429: Stop ordinary shield impacts on depleted directional sectors

The resolved hit rule follows A2FOExtensions. The original tester sequence remains unconfirmed.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Authored directional weapon impact | Armada II family | A hit could persist or reappear over an empty sector, alongside the down effect | The ordinary impact follows its sector and stops at depletion. The paired collapse is suppressed for a resolved hit | Other charged sectors were keeping a visual alive over exposed hull |
