---
"sta64": minor
---

Roots mission scripts come closer to the original: `entity:addWeapon` and `Map:getVisibility` work, a map's own nebulae can be read and removed by their handles, and `Map:loadStarfield` takes its stars from the ODF you name, also after loading a saved game. A field neither the original nor STA64 gives a handle now reads nil instead of a stand-in that counts as true, so a script that calls such a field gets an error as it did in the original.
