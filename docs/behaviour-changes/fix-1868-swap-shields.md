# PR #1871: Weapon swaps and promotions keep the shield fraction of the upgraded maximum

Evidence grade: read from the hook, static (the replace-weapon routine builds and initialises the new unit first, then
copies hull, shields, special energy and subsystems as current/max times the new unit's max); that the new unit's max
already includes the team's shield upgrades is inferred. Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| replace-weapon swap, current shields | Fo3, FleetOps4, Fo4 and any profile that runs the replace special, owner holding a shield-capacity upgrade | the new unit's shields were scaled against its unupgraded maximum, then the upgrade raised the maximum without scaling: a damaged unit lost shields by the upgrade factor on every swap | current shields carry over as the same fraction of the upgraded maximum; a full unit stays full; no cumulative loss | the hook never costs shields on a swap |
| rank promotion, current shields | Fo3, FleetOps4, Fo4 (promotion runs under the FO hook only) | same loss as the swap | same fraction of the upgraded maximum | the promotion uses the same transfer |
