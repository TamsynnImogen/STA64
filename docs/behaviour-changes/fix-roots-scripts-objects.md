# PR #<placeholder>: Roots mission scripts: objects, fields and map

| key / rule | profiles | before | after | why |
|---|---|---|---|---|
| a field that neither the original nor STA64 gives a script handle (entity, player, `Objectives`, timer); a member of the original that STA64 does not bind yet keeps the stand-in | every profile with scripts | a stand-in that counts as true | nil, still counted | the loader answers nil (read from the loader source, static) |
| `Timer.getAll()` | every profile with scripts | listed every timer ever made, stopped ones in their place | a stopped timer leaves its place, later ones move down and the list keeps its length | the loader's list (read from the loader source, static) |
| `Camera.target` read | every profile with scripts | the last centred point only | the last centred place, also when an entity or a path named it | the loader keeps one place (read from the loader source, static) |
| handle from `Entity.add` after a replacement | FO, Roots | named the object that is gone | names the successor, as other handles do | one reference per object (read from the loader source, static) |
| `Entity.Type.BackgroundPlanet`, `Entity.Type.ConstructionObject` | every profile with scripts | matched nothing | match background planets and construction placeholders | their class labels (read from the executable, static) |
| `entity:addWeapon(name)` | FO, Roots | counted, no effect | adds the weapon at the first hardpoint entry, once per class and within `maxExtraWeapons` | read from the loader and the executable, static |
| `Map:getVisibility(pos, player)` | FO, Roots | counted, no answer | shrouded, fogged or visible, from that seat's own sight | read from the executable, static; the rim of a sight circle is interim |
| `UI.teamText` after a load | every profile with scripts | the text from before the load | empty | the engine clears it as it sets up the teams (read from the executable, static) |
| handle of a map's nebula: `class`, `hull`, `hullValue`, `maxHull`, `remove()` | every profile with scripts | nil, the values of a handle naming nothing, no effect | the nebula's class and hull; `remove()` takes the nebula away | they work on the nebula object (read from the loader source, static) |
| `allowConstruction = b` on a map's nebula | every profile with scripts | counted, read back the old value | reads back; building rules stay | the engine asks the switch only when it makes the nebula (read from the executable, static) |
| second argument of `Map:loadStarfield` and `Starfield_Load_New_Background_Geometry` | A2, FO, Roots | ignored | the stars are built again from that ODF; a missing file leaves them (STA64's own rule) | read from the executable, static |
| a script's background and stars after a load | A2, FO, Roots | the map's own | the script's | the choice is saved (read from the executable, static) |
