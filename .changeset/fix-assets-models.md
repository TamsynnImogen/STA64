---
"sta64": minor
---

Assimilated ships and stations show their Borg parts and second textures, by the unit's own race. A unit's repeating model animation now rests unless its ODF sets `animation` or an event plays it, as in the original games. Model files are read closer to the originals: of two nodes with one name the last one counts, node axes cannot carry a size, tracks under `hardpoints` are dropped, bytes after the last record are ignored, and Armada I cuts texture coordinates to the picture.
