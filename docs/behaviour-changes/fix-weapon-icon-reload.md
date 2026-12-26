# PR #2889: Weapon pictures of the selected ship show the reload

Fleet Operations 3.x, Fleet Operations 4 and Roots only; the other games have no weapon pictures.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| reload (`shotDelay`) on a weapon picture | FO3, FO4, Roots | not shown: a weapon with energy looked ready | the bright share grows over a dark picture, from the left for a regular weapon, as a sector from the top centre towards the left for a special one | the hooks draw it so (read from the hooks, static; Roots measured) |
| `shotDelay` under a second | FO3, FO4, Roots | not shown | the whole picture brightens | as above |
| `cannonimp` | FO3, FO4, Roots | not shown | measured against the wait its last shot set, from the delay STA64 gives that shot, a slowed crew included | the hooks keep that wait on the weapon (read from the hooks, static) |
| wait longer than `shotDelay` | FO3, FO4 | not shown | flashes yellow | read from the hooks, static |
| wait longer than `shotDelay` | Roots | not shown | looks ready | read from the hook, static |
| short of special energy | FO3, FO4, Roots | the whole picture blended towards dark yellow | the bright share is energy over the need, the rest dark yellow | read from the hooks, static; Roots measured |
| energy need of a picture | FO3, FO4, Roots | the weapon's `specialEnergyCost` | plus its ordnance's | read from the hooks, static |
| a special weapon that is on | FO3, FO4, Roots | looked ready | flashes light | read from the hooks, static |
| a selected ship that has gone out of sight | FO3, FO4, Roots | its pictures looked ready, or dark yellow when short of energy | its pictures look ready, whatever the charge; a locked weapon stays grey | STA64's own rule: the charge of a ship you cannot see is not told. The hooks ask neither for the owner nor for sight (read from the hooks, static) |
| `buttonSlot = -1` | Roots | picture in `weaponIconColor` | in `systemIconHealthyColor` | read from the hook and the executable, static |
