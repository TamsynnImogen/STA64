---
"sta64": minor
---

In Armada II, Fleet Operations and Roots a regular gun now needs and takes special energy when its ordnance sets `specialEnergyCost`: short of it the gun is silent, and it fires again once the ship has recharged. Special weapons that fire an ordnance cost what the ordnance says, not the weapon file, and `alwaysDeductValues` makes an empty volley of a `cannonimp` pay as well.
