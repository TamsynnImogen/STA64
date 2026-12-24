# PR #2631: Map editor: pitch and roll are kept and drawn

Evidence grade: not measured. This is STA64's own editor; nothing here states a rule of the originals.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| An inspector edit of pitch or roll alone | All | Thrown away: the check for changes compared the heading but not the map record. | Kept, saved, undone and redone. | The check now compares the whole map record and every field of the edit. |
| Tilted ships, stations, moons and wormholes in edit mode | All | Drawn level. | Drawn with the pitch and roll of the map. Play is unchanged. | What the editor saves should be what it shows. |
| Rotating a tilted object by a quarter turn (one object selected) | All | Turned about the object's own axis, which mixed pitch and roll. | Turned about the map's vertical axis; pitch and roll stay. | Several selected objects were already turned that way. |
| A pitch past the vertical | All | The heading in the running view was the opposite of the one read when the map is opened again. | The same heading. | The object turned round on reload. |
| Pitch and roll when editing inside a match, without a map | All | Accepted and lost. | Read-only. | There is no map record to keep them in. |
