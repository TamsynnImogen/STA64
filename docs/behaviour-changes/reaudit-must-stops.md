# PR #1798: Keys with no effect in a game are ignored there (re-audit must-stops)

Evidence grade for every row: read from the executables and hooks, static (each game's key
strings and readers; "no such key" means the game has no string for it). Dormant in shipped data:
no file of the affected game sets a value the rule would act on, so stock play does not change;
mods that set the keys do. The `a1_compat` feature follows Armada I for the keys whose rows say so,
as the command-palette relay flags already did; `maxShields`, `shieldProtection`, `animateOwner`,
`hotkeyLabel` and `flareRadiusMultiplier` change under the Armada I profile only.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `curHealth` | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | the starting hull | not read: a unit starts with full hull (`maxHealth`); Native still reads it | no game reads it from an ODF; it is a save-file label |
| `curShields`, `curShield` | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | the starting shields, and the shield maximum when no maximum key was given | not read: a unit starts with full shields; with no maximum key the Armada II family takes the hull maximum; Native still reads them | no game reads it from an ODF (the hooks bind the name to the live value only) |
| `maxShields`, `maxShield` | Sta1Classic | the shield strength | not read: no shield strength | Armada I has a single health pool and no such key |
| `shieldProtection` | Sta1Classic | parsed into the casualty data (unused by the Armada I hit model) | not read | no such key in Armada I |
| `recycleTime` | Sta1Classic, Sta2Classic | the decommission time | not read: the default time | a Fleet Operations hook key only |
| `invalidAsTarget` | Sta1Classic, Sta2Classic | automatic target selection skipped the unit | not read: the unit is a target | a Fleet Operations hook key only; the stock engines' valid-as-target state is a mission-set mask |
| `boardingPartyStrength` | Sta1Classic, and any profile with the `a1_compat` feature | multiplied the unit's boarding parties | not read: multiplier 1 | no such key in Armada I |
| `addToPlanner` | Sta1Classic, and any profile with the `a1_compat` feature | 0 left the unit out of path planning | not read: every unit is planned around | no such key in Armada I |
| `combat` | Sta1Classic, and any profile with the `a1_compat` feature | 0 turned the unit's attack modes off | not read | no such key in Armada I |
| `resourcesCanHandle` | Sta1Classic, and any profile with the `a1_compat` feature | a mining station's free freighter took the listed resources | not read | no such key in Armada I |
| `shipType` | Sta1Classic, and any profile with the `a1_compat` feature | read (the editor showed it; Armada I formations never used it) | not read | no such key in Armada I |
| `animateOwner` | Sta1Classic | 1 played the owner's animation on each shot | not read: shots of ODF weapons never animate the owner, as with the key absent | no such key in Armada I |
| `hotkeyLabel` | Sta1Classic | a build item's hotkey and the hotkey part of its tooltip | not read: no build hotkey, no hotkey in the tooltip | no such key in Armada I |
| `flareRadiusMultiplier` | Sta1Classic | sized the phaser muzzle flare | not read: the default size | no such key in Armada I |
| `warpEnable`, `ignoreValidAsTarget`, `forceInvalidateTarget` | Sta1Classic, and any profile with the `a1_compat` feature | parsed (no Armada I system used them) | not read | no such key in Armada I |
