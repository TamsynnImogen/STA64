# PR #1780: FO hook keys apply in all three FO profiles

Evidence grade for every row: read from the hooks, static (each key has its string and a code
reference in the 3.x, Evolution and Roots hooks; no string in the Armada I or stock Armada II
executable). The 3.x award and promotion routine is derived, not compared.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Fleet Operations craft keys (`ignoreInterface`, `ignoredAsTarget`, `perceivedNeutral`, `IamGameToTheDeathCondition`, `allowBuildQueuePop`, `createFootprint`, `destroyFootprint`, `giveIsAllowed`, `overlaySod`) | Fo3, Fo4 | ignored | read and applied as in FleetOps4 | every hook build reads them |
| `destroyMeWithResearchStation` | Fo3 | ignored | read and applied as in FleetOps4 | the 3.x hook reads it; Fo4 waits (Roots stores it in another slot, not traced) |
| rank keys (`XPlevel`, `worthXP`, `nextrankXP`, `nextrankClass`, `rankup*`) and the race keys `canGainXP`, `allowGive*` | Fo3, Fo4 | no experience, no promotions, no resource gifts | kills award experience, promotions and gifts follow the FleetOps4 rule (the sim accepts gifts; the HUD gift menu still opens under FleetOps4 only) | every hook build reads them; Roots' rank-up routine is Evolution's byte for byte, Fo3's is derived |
| fighter `clearsFog` | Fo3, Fo4 | a fighter with `clearsFog = 0` still saw | it sees nothing, as in FleetOps4 | every hook build reads it |
| Fleet Operations weapon keys (`preserveStatus`, `overrideSubSystem`, `overrideCeaseFire`, `targetTerrainOnly`, `HardpointShift`, `showInMultiSelect`, `showRange`, `visibleRange`, the replace-weapon log keys) | Fo3, Fo4 | ignored | read and applied as in FleetOps4 | every hook build reads them |
| ordnance `explosionHit`, `explosionShieldHit`, `registerTargetHit` | Fo3, Fo4 | stock impact effects; every hit registered | the ordnance's own impact effects; `registerTargetHit = 0` hits do not provoke | every hook build reads them |
| `cloakingdeviceimp` and `cloakingdevicecontrol` keys (`initialCloak`, `phaseCloak`, `disableShield`, `decloakShieldDelay`, `disableWeapons`, `energyDrainRate`) | Fo3, Fo4 | `cloakingdeviceimp` cloaked by the stock rule without these keys; `cloakingdevicecontrol` did nothing | both follow the keys as in FleetOps4 (initial cloak, phase, shields and weapons while cloaked, drain) | every hook build has the classes and reads the keys |
| FO special classes (sleeper agent, saboteur, ram, detector, repair weapon, terrain artillery), `unitorpedo`/`unibeam` effects, `cloakdetector` reveal | Fo3, Fo4 | not applied | applied by the FleetOps4 rule; Fo3 keeps the defaults of `extraWeaponTimerReset` and `boardingCrewSubtract` | every hook build has the classes; the 3.x hook lacks those two keys |
| cannon muzzle choice (`cannonimp`, `HardpointShift`) | Fo3, Fo4 | stock muzzle | the FO muzzle choice | every hook build has the class and key |
| numbered `shotDelay#` as the plain reload when `shotDelay` is absent | Sta1Classic, Sta2Classic | the first numbered delay | the plain key only (absent: STA64's default) | neither engine has numbered keys |
| `destroyFootprint` and `createFootprint` on destruction | FleetOps4 (and Fo3, Fo4 with this PR) | footprint kept when `destroyFootprint = 0` | footprint kept whenever `destroyFootprint` is present, unless `createFootprint = 1`; the value of `destroyFootprint` is ignored | the hooks read only whether `destroyFootprint` is present and then release the footprint by `createFootprint` alone (read from the hooks, static; bug-compatible) |
| replay format | every profile | format 25 recordings replayed | format 26; format 25 recordings are refused | allied gifts, the FO cloak and other rules now differ under Fo3 and Fo4 where the content digest may not move, so an older recording would desync |
