---
"sta64": minor
---

Assimilated ships and stations show their Borg parts and second textures, by the unit's own race; in Armada II, Fleet Operations and Roots that includes every ordinary Borg ship whose model has a second texture, as in the originals. The repeating model animation of a unit, a planet, a moon or a nebula now rests unless its ODF sets `animation` or an event plays it, as in the original games; Armada I planets turn slowly by `Rotation` instead. Model files are read closer to the originals: of two nodes with one name the last one counts, node axes cannot carry a size, tracks under `hardpoints` are dropped, bytes after the last record are ignored, and Armada I cuts texture coordinates to the picture.
