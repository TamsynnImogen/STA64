# PR #1923: [#1800] Exclude disabled resource costs from fractional recycling and yard choice

| key / rule | profiles | before (STA64) | after | why |
| --- | --- | --- | --- | --- |
| Disabled resources in fractional recycling | FleetOps4, Fo4 | Authored cost counted for yard choice and returns | Use the owner's resolved cost for both. Explicit amounts retain their own rule. | The race cost getters exclude unused resources. Synthetic reproduction on #1800. |
