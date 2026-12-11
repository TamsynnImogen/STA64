# Behaviour changes

STA64 follows the original engines bug-compatibly. This file records every
place where a PR removed or changed behaviour STA64 already had, so that
anyone who relied on the old behaviour can see what it was, what it is now and
why. Pure additions do not go here.

- One section per PR, newest first; one row per behaviour.
- A PR that removes or changes existing behaviour appends its section in the
  same PR and carries the same table in its PR body.
- Evidence grades are those of AGENTS.md: measured / read from data / read
  from the executable, static / not measured.
- Generic descriptors only: key names are fine; no stock names, values,
  addresses or counts (clean-room rules, "Research and game files").

## PR #NNNN: Recycling yards and build-item limits follow each game

Evidence grade for every row: read from the executable, static (Armada I and stock Armada II; the Dominion
War and Evolution engines run the stock Armada II yard loader unchanged) and read from the hook, static
(the three Fleet Operations hooks). Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `decommissionFacility` absent on a `shipyard` | Sta2Classic, Fo3, FleetOps4, Fo4 | the yard takes no decommissioned ships | it takes them | the Armada II yard loader defaults the key on |
| `decommissionFacility = 1` on a `starbase` | Sta2Classic, Fo3, FleetOps4, Fo4 | the starbase takes decommissioned ships | it does not | the Armada II starbase class turns the flag off after loading |
| `decommissionFacility = 1` on any station | Sta1Classic | the station takes decommissioned ships | the key is not read; no Armada I yard takes them | Armada I has no such key |
| negative `dilithiumRecyclingFraction` / `metalRecyclingFraction` | every profile | clamped to 0: the yard paid nothing back | the yard's race fraction applies | the loader's default is negative and means "use the race's" |
| `buildItem#` past the engine's item count | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | every authored item was offered | items past the engine's fixed count are ignored (Native still reads all) | each engine reads a fixed number of items |
| `pushBuildItem#` | Sta1Classic, Sta2Classic | queued on completion | not read | neither Armada executable has the key |
| `pushBuildItem#` on classes other than shipyard, starbase, research | every profile | queued on completion | not read | the hooks read it only in the shipyard and research station loaders |


## PR (#1773): panel group tint read from the install's button ODF

Evidence grade: read from data (the `colorNormal`, `colorMouseOver`, `colorPressed` keys of the shared button ODF); that the engine tints by their ratios is read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| hover and pressed tint of the button panel group | Sta2Classic stock HUD | fixed per-channel factors in code, measured at one window size | per-channel ratios of the shared button ODF's `colorMouseOver` and `colorPressed` to `colorNormal`; no tint when the install's ODF lacks the trio | clean-room (ADR 0003): no game-file values in code; the original reads them from the ODF |
## PR #1788: HUD name colours, status tiers and tooltip delays follow each game

Evidence grade for every row: read from the executable and the hook DLLs, static (Armada I, stock
Armada II, the Fleet Operations 3.x and 4 engines with their hooks, the Roots engine with its hook).
Not measured on the bench (#1772 lists the checks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| selected name colour (single and builder panel) | Sta2Classic | `nameTextColor`, else `infoTextColor` | `infoTextColor` | stock Armada II has no reader of `nameTextColor` |
| selected name colour | Fo4 | `nameTextColor`, else `infoTextColor` | `shipNameColor`, else `infoTextColor` | the Roots hook reads `shipNameColor` in that place and never `nameTextColor` |
| selected class colour | Sta2Classic | `classTextColor`, else `infoTextColor` | `infoTextColor` | only the Fleet Operations hooks read `classTextColor` |
| info-bar name colour (unit under the pointer) | all | `shipNameColor`, else the theme's text colour | `infoTextColor`, else the theme's text colour | every engine draws that name in `infoTextColor` |
| readout tier colours (`systemIconHealthyColor`, `systemIconLowColor`, `systemIconCriticalColor`) | Fo4 | fixed tiers at a half and a quarter; zero took `systemIconDestroyedColor` or the palette | tiers on the owner race's `crewYellowStatus` / `crewRedStatus`; zero is critical unless the layout states `systemIconDestroyedColor`; negative is grey | the Roots engine picks these colours on the race's thresholds |
| tooltip delays | Sta1Classic, Fo3, FleetOps4, Fo4 under a stock look; Sta2Classic under the Armada II look without the stock font | STA64's own delays | `tooltipDelay` / `verboseTooltipDelay` of the component ODF, else the engine's default (Armada I's verbose default is shorter) | every engine reads the component ODF |
| `verbose` in unit and weapon ODFs | all | used when `verboseTooltip` was absent | not read | the unit and weapon readers read `verboseTooltip` only |
| `verboseTooltip` in command ODFs | all | used when `verbose` was absent | not read | the command reader reads `verbose` only |
| `weapon<n>IconPos` | Sta2Classic, Native | weapon pictures placed on the selected panel | none | only the Fleet Operations hooks (Roots included) read it |
| `captainNameColor` | all | coloured the captain row, the construction rig's job text included | colours an A2FOExtensions captain name only; the job text takes the row's own keys, then `infoTextColor` | no engine or hook reads it; A2FOExtensions colours its captain name with it |

## PR #1780: FO hook keys apply in all three FO profiles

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

## PR #1776: FO loading screen follows the Fleet Operations hook

Evidence grade for every row: read from the executable, static (the hook that reads the loading-screen
ODF; its defaults are the same in all three hook builds). The zero colour is read from the file image
(static); how the draw routine treats a negative thickness is not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a mounted loading-screen ODF | Sta1Classic, Sta2Classic, Native | read and drawn under any stock UI look | not read; the screen's own look stays | neither Armada executable reads the file; only the Fleet Operations hook does |
| a key the ODF lacks (bar position, size, tip text, tip sprite) | Fo3, FleetOps4, Fo4 | STA64's own placeholder fractions | the hook's own default for each key | the hook has fixed defaults |
| bar colours absent | Fo3, FleetOps4, Fo4 | the theme's fill colour | the zero colour (black) | the hook's default is the zero colour |
| `loadbarColorEnd` absent | Fo3, FleetOps4, Fo4 | the start colour | the zero colour: the bar fades from the start colour to black | the hook does not fall back to the start colour |
| values beyond the window | Fo3, FleetOps4, Fo4 | every number clamped to 0..1 and the bar kept inside the window | taken as written, a bar may run past the window; only a number that is not finite falls back to the default | the hook has no range checks |
| `loadbarVertical` | Fo3, FleetOps4, Fo4 | filled bottom-up on the plain axes | the hook's swapped axes (position x scales with the window height, position y and the thickness with its width, the length with its height), growing top-down | the hook computes it so |
| `loadbarInvert` | Fo3, FleetOps4, Fo4 | mirrored the fill along the bar only | starts at the far end and also negates the thickness: a horizontal bar extends upward from its y, a vertical one leftward from its x | the hook negates length and thickness |

## PR #1746: Admiral's Log scoring and opening follow the Armada II engine

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet Operations
engines and hooks leave the routines unchanged). Native and Armada I have no log.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| fallback weights | Sta2Classic | the entry's value was replaced by a fixed value kept in the code when the header lacked it | an absent or non-numeric entry keeps the engine's own built-in value | the engine keeps the built-in when the lookup fails |
| where weights are read | Sta2Classic, Fo3, FleetOps4, Fo4 | the scoring header was read directly | `RTS_CFG.h` with its includes, case-sensitive | the engine parses the rules header, which includes the scoring header |
| economy weights | Sta2Classic, Fo3, FleetOps4, Fo4 | not scored (only 8 military and colony weights) | dilithium, latinum, metal, biomatter and trade weights; the crew weights stay unread | the engine reads these and never the crew ones |
| score formula | Sta2Classic, Fo3, FleetOps4, Fo4 | military points as a float sum, shown with no decimals | counts cut toward zero, columns cut toward zero, whole-number running totals; score = winners' bonus + military + economy + science (pods times a fixed factor) | the engine's integer pipeline |
| biomatter race economy | Sta2Classic, Fo3, FleetOps4, Fo4 | not scored | uses only the biomatter weights; other cells show "-"; its economy total is never reset, so it grows with every log built for the same seat slot while the program runs (bug-compatible) | the engine's economy screen starts that race's total from the slot's previous value |
| military screen | Sta2Classic, Fo3, FleetOps4, Fo4 | killed, built and lost texts, a peak of combined forces, "gained and lost" colonies | ships and stations each with killed, lost, built, highest live count and the kill ratio with two decimals (0.00 when nothing was lost); planets; total | the engine's military screen |
| log opens | Fo3, FleetOps4, Fo4 | no log | log kept like Sta2Classic | same engine code |
| log opens after | Sta2Classic | only an Instant Action game with a result | every game end: Instant Action, campaign missions (won, lost, quit), multiplayer, and quit to the main menu (interim, not traced); not after the map editor, a tutorial, an in-game load or restart, or exit to the desktop | the engine's post-game gate |
## PR #1745: HUD officer text keys, hover-bar percent sign and trade label follow each game

Evidence grade for every row: read from the executable, static (Armada I, stock Armada II; the Fleet
Operations engines and hooks leave the routines unchanged, except where a row says otherwise). The
label's size and place on a trade button, and Armada I's info bar, are not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| officer readout tooltip | Sta2Classic, Fo3, FleetOps4, Fo4 | a key guessed from the player's race name, else the default officer keys | the player's race ODF `officerTooltip` and `officerVerboseTooltip`, defaults when absent | the engine reads the keys from the race ODF; a name is no key |
| officer readout tooltip | Sta1Classic | a key guessed from the player's race name | the `officerTooltip` and `officerVerboseTooltip` of the player's race GUI cfg, defaults when absent; the race ODF's own keys are not read | Armada I reads them from the cfg |
| officer word of a build tooltip's cost line | Sta2Classic, Fo3, FleetOps4, Fo4 | a key guessed from the builder's race name | the player's race `officerRes`, default key | the engine uses the user team's race |
| officer word of a build cost line | Sta1Classic | a key guessed from the first letters of the item's race name | the item's race `officerRes`, default key (which race counts is not settled, the item's stays) | a mod's own key was missed |
| "requires n officers to operate" text | Sta2Classic, Fo3, FleetOps4, Fo4 | count, then the fixed "to operate" text | count, the selected object's race `officerRes` word, then the fixed "to operate" text | the engine inserts the word |
| "requires n ... to operate" text | Sta1Classic | the fixed "to operate" text | the race's `officerOperate`, default the fixed key | Armada I reads the key |
| hull, shields and special-energy percentage on the hover info bar (also mode 0 and the mode-2 fallback) | Sta2Classic, Fo3, FleetOps4, Fo4 | the bare number | the number and a percent sign (modes 1 and 2 text unchanged) | the engines append it; Armada I keeps the bare number (not read) |
| trade button label | Sta2Classic, Fo3, FleetOps4, Fo4 | none | commands with `displayTrade`: the exchange rate of dilithium or metal as a whole percentage (`isBuy`: the inverse), zero for other resources | the engine draws it |

## PR #1727: Borg flight model follows the Armada II engine

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet
Operations engines and hooks leave the routines unchanged). The control frame rate is STA64's
existing assumption (not measured).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `physics = "borg"` units | Sta2Classic, Fo3, FleetOps4, Fo4 | flew the smooth model with its default keys (turn, then go, nose first) | fly the Borg control: velocity servo in any direction, the nearest side leads, Borg spin law; the smooth turn and braking limits do not apply to them | the engine gives them the Borg control |
| Borg warp entry | Sta2Classic, Fo3, FleetOps4, Fo4 | nose within the smooth cone of the goal and above 0.9 of impulse speed | facing within ten degrees of the facing it wants, at any speed; warp travel along the velocity | the Borg control's warp check |
| Borg drift and warp travel | Sta2Classic, Fo3, FleetOps4, Fo4 | along the nose | entering warp and at warp: toward the goal; leaving warp and adrift: along the velocity; adrift, the facing wanted becomes the current one | the Borg control moves by the velocity it asks for; its drift resets the facing wanted |
| Borg attacker in range | Sta2Classic, Fo3, FleetOps4, Fo4 | brakes and turns its nose to the target | brakes; no turn to face | the Borg control has no facing servo |

## PR #1726: physics selector and Borg flight keys are read per game

Evidence grade for every row: read from the executable, static (stock Armada II;
the Fleet Operations engines and hooks leave the routine unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| physics file without a positive `combatSpeed` | Sta2Classic, Fo3, FleetOps4, Fo4 | the unit moved at its `impulseSpeed` (combat speed taken as the impulse speed) | the unit never moves, with a load warning | the engine gives such a craft no flight control |

## PR #1725: planets, asteroids and wormhole keys follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I, stock
Armada II, both Fleet Operations hook builds, Roots).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| starfield ODF entries | A2 family, Native | every integer key of the starfield ODF (not ending in `.scale`) drew that many stars with the key as sprite | only `bstar.<n>`, `mstar.<n>` and `cstar.<n>` with `<n>` below the `ART_CFG.h` limit per layer are entries; other keys draw nothing | the engine looks up exactly those keys and no others |
| starfield source | A1 | the map's starfield ODF, read as above | no ODF; each layer's count comes from `ART_CFG.h` and draws its one representation | Armada I reads no starfield ODF |
| `orbitingSpeed` | all | the whole asteroid field turned at the value read as degrees per second | no field turn (interim: the force model it drives is not implemented) | the original uses it as the strength of the forces between rocks, not as a spin |
| `minAsteroids` / `maxAsteroids` defaults | all | a field without the keys made STA64's own smaller range of rocks | the engine's own defaults (named constants); a maximum below the minimum gives the minimum | the engine's class defaults |
| `criticalHitPercent` | all | read into the unit's typed stats (nothing used it) | not read | no effect in any game (Armada I's value cancels out; the A2 family never reads it) |
| `GetTranswarpExitWormhole` | A1 | answered for any sensor array holding a generated wormhole | only for a sensor array whose class has `isTranswarpGate` | the engine checks the flag first |

Added (not changes): `expireOnClose` on a wormhole class (A2 family) makes its gates
expire after closing, as the mission call already did; `GetNearestTranswarpGate` and
`GetTranswarpExitWormhole` on the `A2` mission table.

## PR #1724: cloaking core follows each game's rule

Evidence grade for every row: read from the executable, static (Armada I,
stock Armada II, the Roots engine); the Fleet Operations decloak row is read
from the hook DLLs, static. Native follows the stock Armada II rules here.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `effectTimer` absent on a cloak class | all | 0: the cloak engaged and disengaged at once | the engines' default time | the cloak classes' parameter default |
| `energyDrainRate` on `cloakingdevice` | all | drained special energy while engaging and cloaked | ignored (no effect) | the plain device never reads it |
| `energyDrainRate` while engaging (`cloakingdeviceimp`) | all | drained while engaging and cloaked | drains only while fully cloaked | the FO hook's device drains in the cloaked state only |
| special energy refill | all | refilled at `specialEnergyRate` while cloaking | no refill while engaging, cloaked or disengaging | the engines skip regeneration for a cloaking craft |
| `disableWeapons` on `cloakingdevice` / `phasecloakdevice` | all | read: 0 let the ship fire from its cloak | ignored; the stock devices hold every weapon from engage to the end of disengage, `cloakEnable` specials included outside Armada I (interim until the stock fire gates) | a nebula key in the stock engines; their devices never read it |
| firing from a cloak | all | the ship that fired dropped its cloak (unless enhanced or an Armada I cloak special) | firing never decloaks | no engine or hook decloaks a ship because it fired |
| decloak order while engaging | Sta1Classic, Sta2Classic, Native | stopped the engage at once | ignored; the engage goes on | the engines decloak only a fully cloaked craft |
| decloak order while engaging | Fo3, FleetOps4, Fo4 | stopped the engage at once | the engage finishes and a full disengage starts at once | the FO hooks' decloak does this for every device |
| cloak button while a cloak engages (stock devices and `cloakingdeviceimp`) | all | stopped the engage at once | ignored | the stock devices ignore a trigger while engaging; the FO hook's device acts on one only while off or fully cloaked (read from the hook DLLs, static) |
| replay format | all | format 22 | format 24 (23 is taken by #1721); recordings of format 22 are refused | most of these rules leave the content digest unchanged, so an older recording with a cloak would be accepted and then desync |
| `detectTimer` | Sta1Classic | read into the detector's duration (unused by any rule) | not read (no effect) | the engines copy and save it, never read it |

## PR #1723: weapon index for ships and bio-pulse keys follow each game's rule

Evidence grade for every row: read from the executable, static (stock Armada II;
the Fleet Operations builds run the same routines unchanged). Armada I has no bio
pulse class.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `chargeDelay` | A2, FO | added to `mainDelay` as the wait before the main unit's shot | no effect | the engine reads it in the constructor only |
| `mainDelay`, `damageRate`, `specialEnergyLossRate` absent | A2, FO | zero | the engine's constructor defaults | the constructor sets them |
| bio pulse length | A2, FO | ended a fixed time after the cast | no time limit: ends when the main unit's special energy is gone (or the group breaks up) | the fleet routine ends it on empty energy only |
| bio pulse energy drain | A2, FO | drained from the cast; the pulse ended when a tick's cost could not be paid | drains from the main unit's shot on, down to zero, and ends there | the fleet routine drains only after the main shot |
| bio pulse damage | A2, FO | `damageRate` a second for every supporting ship | `damageRate` a second for every ship of the group, the main unit included | the fleet routine multiplies by the whole group |
| Mine order on an enemy ship | A2, FO, Native | refused; the right-click attacked or moved | a freighter with `weaponIndexForShips` attacks it with that weapon; the right-click and Mine button offer it | the freighter's command and cursor routines |

## PR #1722: special-weapon autonomy default and forced fire effects follow FO's rule

Evidence grade: read from the executable, static (Armada I, stock Armada II,
the 3.x hook; the Evolution and Roots hooks read the key).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `initialShotDelayModifier` | Sta1Classic, Sta2Classic, Fo3 | scaled the first shot's delay | ignored; the first shot uses the profile's normal rule | only the Evolution and Roots hooks read the key; stock and 3.x data do not use it, so only mod data is affected |

## PR #1721: smooth flight follow-ups, turn limits against the unit's own impulse speed

Evidence grade: read from the executable, static (the factor takes the craft's own impulse speed).

| key / rule | profiles | before (STA64, #1717) | after | why |
|---|---|---|---|---|
| turn limits while a temporary cap lowers the speed limit (attack approach, group pace, gravity slow, chant) | Sta2Classic, Fo3, FleetOps4, Fo4 | the speed over the capped limit, so a craft slowing to a cap turned with raised limits | the speed over the unit's own impulse speed: impulse-level limits while slowing | the cap is not the craft's impulse speed |
| replay format number | all | 22 | 23 (format 22 is refused) | the rule changes of #1717 do not move the Sta2Classic content digest, so old recordings would be accepted and diverge |

## PR #1720: Borg bore range and missile detonator follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I,
stock Armada II, the Fleet Operations engines); the absent-key default of
`attackRange` is inferred.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| bore beam length | all | the beam ran while the target stayed within the weapon's range | the beam is destroyed when longer than the ordnance's `attackRange` (absent: zero) | every engine's bore hit checks it |
| attack order with `missileDetonator` | Sta2Classic, Fo3, FleetOps4, Fo4 | a craft whose only weapon was the detonator refused attack orders and got no attack cursor; an armed one closed to its regular weapons' range | the order is taken, the cursor is offered, the craft closes to the detonator's range and fires it; the attack ends after it fires (interim) | the engines turn the attack into the commanded special-weapon task |

## PR #1719: psionic insanity and boarding delay follow each game's rule

Evidence grade for every row: read from the executable, static (the crew
threshold inferred as one or more).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| psionic insanity gate | Sta2Classic, Fo3, FleetOps4, Fo4, Native | gated on the race's `canBeCommandeered`; no crew check | gated on `affectedByPsionicInsanity` (default 1) and a crew of one or more | the engine's insanity routine tests the race flag and the crew |
| commando boarding | all | the team boarded at the hit | it boards `timeDelay` after the hit; lost if its target is gone | the engine creates a timed boarding effect that acts on expiry |

## PR #1718: info bar special energy text follows FO's display mode

Evidence grade for every row: read from the executable and the Fleet
Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `specialEnergyDisplayMode` = 1 | Fo3, FleetOps4, Fo4 | info bar special energy shown as a percentage | `now / max`, rounded half to even | the FO hooks' info-bar text rule |
| `specialEnergyDisplayMode` = 2 | Fo3, FleetOps4, Fo4 | percentage | ready text / empty text / seconds until full | the FO hooks' info-bar text rule |

## PR #1717: smooth flight, at-rest turn fractions and Fleet Operations braking

Evidence grade for every row: read from the executable, static (stock Armada II; the
Fleet Operations engines are the same routine; the braking row from the three FO hooks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `turnOmegaFractionAtRest`, `turnAlphaFractionAtRest` | Sta2Classic, Fo3, FleetOps4, Fo4 | turn rate and acceleration scaled by `f + (1 - f) s`, `s` the share of impulse speed clamped to 0..1: a craft with a low fraction turned slowly or not at all from rest | scaled by `f + (1 - f) max(1, s)`: no effect at or below impulse speed, at rest included; above impulse (at warp) the rates rise | the original's factor never goes below 1 |
| turn limits at warp | Sta2Classic, Fo3, FleetOps4, Fo4 | a craft at warp turned with its impulse-speed limits | the limits see the warp speed, so the fractions raise them | the original computes the factor from the craft's actual speed |
| leftover turn with no turn acceleration at rest (#1038, #1310) | Sta2Classic, Fo3, FleetOps4, Fo4 | a craft with no turn acceleration at its speed braked a leftover turn at its full-speed turn acceleration and could not start a turn | removed: the turn acceleration no longer drops at rest, so the normal controller runs and a leftover turn is braked at the turn acceleration | the interim rule existed only because of the wrong factor |
| held craft (a script's speed 0) | Sta2Classic, Fo3, FleetOps4, Fo4 | turned at its at-rest rate | turns at its impulse-speed limits | follows from the factor |
| `backwardAccel` | Fo3, FleetOps4, Fo4 | ignored; braking to a stop at the forward acceleration | braking to a stop (no target, arrival, facing a target, nothing left ahead of the craft) at `backwardAccel` times the forward acceleration (`brake_accel` switch) | the FO hooks patch the controller so; stock Armada II still ignores the key |

## PR #1716: mining and economy keys follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I, stock Armada II, the
three Fleet Operations hook builds, the Roots engine for the stop row). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| freighter hold | Sta1Classic | `maxdilithium`, else a fixed fallback | `maxScrap`, else the engine's default; `maxdilithium` ignored | Armada I's freighter class reads `maxScrap` as its hold and has no `maxdilithium` key |
| `<resource>ConversionRate` | Sta2Classic, Fo3, FleetOps4, Fo4 | not read: a station banked the unloaded resource | a mining station or starbase with a rate above zero banks the amount times the rate as biomatter | the engine's transfer routine |
| `speedFractionCarryingLatinum` | Sta2Classic, Fo3, FleetOps4, Fo4 | not read: a latinum freighter moved at full speed | its speed cap is interpolated by the latinum load; the cap bounds warp too, so a laden freighter under one cannot enter warp and drops out of it | the freighter's simulate routine |
| `explosionUnitsPerLatinum` | Sta2Classic, Fo3, FleetOps4, Fo4 | not read: a latinum freighter died with its usual explosion | dying with latinum aboard, it explodes with its self-destruct explosion over load times the value | the freighter's explode routine |
| `destroyed<Resource>Cost`, `destroyedCrewCost` | Fo3, FleetOps4, Fo4 | not read | the owner pays them at lethal damage, when the dying phase starts, once (negative refunds; a pool floors at zero) | the hooks' destroy routine |
| stop order on a marked freighter | Fo4 | the freighter stopped | a human player's freighter whose `explosionUnitsPerLatinum` holds the Roots marker value goes back to mining | the Roots engine's stop handler |

## PR #1714: FX and explosion keys follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I,
stock Armada II, the engine every Fleet Operations build runs and the FO 3.x
hook).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `length` absent | all | the fireball lived as long as its sprites' flipbooks | the fireball lives the engine's default length and cuts sprites still playing | the engines start the countdown at the prototype's default |
| `rate`, `radiusFactor`, `fadeFactor` absent (ring) | all | no shockwave ring was drawn | the ring grows, fades and ends with the engine's defaults | the shockwave class defaults every key |
| `rays`, `texture`, `dbName` absent | all | no ring mesh, no ring, no fireball model | the engine's default ray count, ring texture and explosion model | as above |
| `color` absent (ring) | all | the ring's tint stayed zero, so the ring was not seen | the engine's default tint | as above |
| self-destruct or ground-ordnance shockwave without `rate` or `radiusFactor` | all | no blast: the unit's self-destruct or the ground ordnance dealt no shockwave damage | the blast grows at the default rate to the default radius factor and deals its `damageBase` | the shockwave class defaults both keys |
| shield-hit damage tint | Fo3 | tinted by shield strength | always white, whatever `SHIELD_EFFECT_DAMAGE_COLORED` says | the FO 3.x hook removes the engine's tint branch |
| `logoFileNames` | Sta1Classic, Sta2Classic | its texture was drawn through `logoDecal#` | ignored; the registry text of `logoDecal#Text` stays | neither engine has the key |

## PR #1713: GUI sprite lookup order, global art first as in the original

Evidence grade: read from the executable, static (stock Armada II and both Fleet Operations hook builds;
Armada I not compared, its order is unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| GUI sprite lookup order | Sta2Classic, Fo3, FleetOps4, Fo4, Native | the race's `interfaceSprites` table first, the global GUI sprite file second | global file first, race table second, first definition wins | the original loads the global file first and returns the first definition of a name; visible: race-specific opener and icon art in Fleet Operations and Roots installs is replaced by the global art unless a mod sets the new key |
| `interfaceSpritesOverrideGlobal` (new race ODF key, STA64 extension) | all | n/a | `1` puts that race's table first again; default 0 | the original engines do not read it, so a mod that sets it still runs on them |
| GUI sprite lookup order | Sta1Classic | race table first | unchanged (not compared yet) | not measured |

## PR #1712: menu openers use the engine's fixed icon and tooltip table

Fixes a regression from #1710. Evidence grade for every row: read from the executable, static (stock Armada II,
Roots engine and hook, both Fleet Operations hook builds: the same in every Armada II family profile).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| formations opener icon | Fo4, Fo3, FleetOps4 (install menu `formations`) | since #1710 a text button, because sprite names were guessed from the menu key | the fixed formations opener sprite, as the shared opener | the engine fixes the opener's sprite name per menu type in code |
| formations opener tooltip | Armada II family | a tooltip key that exists in no install | the engine's formations tooltip key | the engine's table |
| opener sprite names | Armada II family | names guessed from the install's menu key | one fixed name per menu type (orders, build, research, evolve, trade, formations, ai) | the engine's table; the art itself stays config |
| opener with a missing sprite | Armada II family, stock HUD | a text label | an empty cell, still clickable, with its tooltip | the engine draws nothing for a missing sprite and has no opener label |

## PR #1711: unit voice events follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I,
stock Armada II, both Fleet Operations hook builds; the Roots engine's own
order handler for the super-repair row).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `eventAcknowledge` on move orders | all | a move said the unit's `eventAcknowledge` line | a move-type order (move, warp, guard, patrol, scout, forming up) says `eventMove`; `eventAcknowledge` is for build, mine, search and destroy, autonomy, colonize and (interim) special-weapon orders | the engines' order handlers say the move topic for move-type orders |
| attack line fallback | all | an attack without `eventAttack` said `eventAcknowledge` | silent | no engine falls back |
| speaker fall-through | all | the first ordered or selected unit **that had a line** spoke | the first own unit speaks; when it has no line, nobody does | the engines say the line of the flagged unit only |
| stop, repair, transport, alert, decommission, recrew orders | all | silent | say `eventStop`, `eventRepair` (no shipyard: the fixed cannot-repair line), `eventTransport` (ships only), the alert keys (absent: the fixed alert line, not under Fo3), the fixed decommission and recrew lines | the engines' order handlers |
| priority repair | Fo4 | silent | the repair line (or the cannot-repair line) | Roots routes the super-repair order through the repair path |
| priority repair | other profiles | silent | `eventAcknowledge` | the engines acknowledge it |
| voice cooldowns | all | fixed gaps between select lines, between order lines, between any two unit lines, and between alerts of one kind | none of these; each event's `TriggerInterval` (engine default when absent) applies per event to every caller | the engines have no captain-voice cooldown (Armada II writes and never reads it) |
| same-topic suppression | Sta1Classic | the fixed gaps above | the same captain topic again in quick succession is silent | Armada I's captain voice |
| voice bus admission | all | a line asked for while a voice line played was dropped | an event line with `Voice` on (the default) waits by `SoundPriority` (0 dropped, 1 back of the queue, 2 front); `Voice 0` lines take a single effect slot and are dropped while it is busy; a plain file name keeps the old rule | the engines' event audio queue |
| event name case | all | event names matched in any case | exact case only; a mismatch is silent | the engines compare event names exactly |
| sound pick | all | rotated through the event's sounds | random | the engines pick at random |
| race fallback | all | no sound tagged for the race: untagged sounds, then any race's | with `Table`: the race's tagged lines plus the untagged ones, else silence; without `Table`: the last `Sound` line | the engines' event tables |
| FO combat variants | Fo3, FleetOps4, Fo4 | not read | select within a short time after the unit last fought says `eventSelectAfterCombat`; an unknown variant name says the base line; an absent one is silent (FleetOps4, Fo4) or the base line (Fo3) | the Fleet Operations hooks |
| `audio.odf` absent keys | all | the stock file's values | the engine defaults | the engines' own defaults; only the maximum distance is applied today |

## PR #1710: command palette flags and dest follow each game's rule

Evidence grade for every row: read from the executable, static (stock Armada
II, both Fleet Operations hooks, the Roots engine; one rule for the whole
Armada II family, only the data differs). Not measured in game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `transporter` | Sta2Classic, Fo3, FleetOps4, Fo4 | the sim refused a transport order from a unit with `transporter = 0` | the sim takes the order; the flag gates only the player's palette (stock HUD by the command's source, STA64 HUD by the flag) | the original's order path has no reader of the flag |
| `transporter` (sim gate) | Native | the sim refused a transport order from a unit with `transporter = 0` | the sim takes the order; the player's palette still hides the command for such a unit (STA64 HUD by the flag) | one sim rule for all profiles: the flag is a palette gate; a script or computer player order is no longer refused for it (STA64's AI issues none) |
| `transporter` absent (STA64 HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | an original ODF without the key could transport (any crewed unit) | the palette does not offer transport | the engine's default for the flag is off |
| `facility`, `has_crew` (recrew) | Sta2Classic, Fo3, FleetOps4, Fo4 | stations only; an absent key counted as on | any ship or station with both keys 1; absent is off | the engine makes the recrew helper only when both flags are set, on any ship or station |
| orders, formations and AI menu openers (stock HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | shown when a command inside the menu passed for the selection | orders: any selected unit has `ship` or `facility`; formations: the first selected unit has `ship`; AI: any selected unit has `alert` | the engine opens these menus by fixed rules, not by their contents |
| command key with a target (stock HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | always armed the pick, waiting for a click | gives the order at once when the object under the cursor has a flag the command's `dest` names (empty space counts as `spatial_object`); a command without a target goes out at once | the engine's execute check on a key press |
| unknown names in `source` / `sourceNot` | Sta2Classic, Fo3, FleetOps4, Fo4 | counted as a flag that is off (a `source` name made the command unavailable) | ignored | the engine drops names it does not know when it reads the lists |
| object with no flag at all | Sta2Classic, Fo3, FleetOps4, Fo4 | got every command with an empty source list | gets no command unless the command names a `sourceNot` | the engine's availability check |
| `show_sw_autonomy` default | Sta2Classic, Fo3, FleetOps4, Fo4 | on with any fraction of `maxSpecialEnergy` | on with at least one whole point | the engine reads the key as an integer |
| `alert` default | Sta2Classic, Fo3, FleetOps4, Fo4 | on for producer classes except one | on for every producer class | the producer constructor defaults it to on |

## PR #1709: ODF keys with no effect are ignored per game

Evidence grade for every row: read from the executable, static. Depends on
the added gate drain (`drainRate` on the wormhole generator, A2 family).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `TurnModifier`, `HitModifier` (chant) | all | the chant multiplied the unit's turn rate and divided the hit roll | no effect; fields removed | the chant class stores both and nothing reads them |
| `SpeedModifier` (chant) | Sta1Classic | the chant scaled impulse speed | no effect (A2 family unchanged) | Armada I's class stores it and never reads it |
| `facility`, `has_crew` | Sta1Classic | a value of 0 turned off a station's recrew (sim and LCARS button) | not read; recrew follows the class | Armada I reads no command-palette flag |
| `timeAtMaxSize` (black hole, flux wave) | Sta2Classic, Fo3, FleetOps4, Fo4 | the ODF value set the full-size hold | the engine default hold | the original looks the key up under a name no ODF line matches |
| `scaleCount` (utritium beam) | A2 family | the ODF count sized the field | the engine's own constructor count | the class stores it and never uses it |
| `extractionInterval` (resource extraction beam) | A2 family | drained in pulses of the ODF interval | drains every tick: same total, a spark every tick | no game reads the key |
| `lifetime` (wormhole generator) | A2 family | the gate closed after the ODF time | no time limit: closes when switched off or when `drainRate` cannot be paid | the original counts the timer down but never tests it |

## PR #1708: hardpoint target keys follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I,
stock Armada II, both Fleet Operations hook builds). The Roots engine's own
routines were not compared yet.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `hullTargetHardpoints`, `criticalTargetHardpoints` (beam aim) | Sta1Classic | beams rolled to hull or critical aimed at those key nodes | the beam ends at the target root; the keys no longer count toward the beam-target gate or the beam digest | Armada I does not read the keys |
| `criticalTargetHardpoints` (mine aim) | Sta2Classic | a mine steered to the critical key's node | a mine rolls a hit location and steers to that location's node nearest the target centre; crew and hull locations go to the root | stock Armada II does not read the key |
| `hullTargetHardpoints` (drawn beam end) | Sta2Classic (interim) | the end was a node of the hull key chosen by the shot hash | the node of the rolled location's list nearest the muzzle (the display location is rolled from the shot hash over the target's hit weights) | stock Armada II does not read the key; the roll at fire time is still TODO |
| extra and assimilated weapons (firing node) | Sta2Classic | fired from the unit centre | fire from the first weapon slot's node | the original uses the first slot's node when no extra-weapon list applies |
| `extraWeaponHardpoints` | Sta1Classic, Sta2Classic | n/a (not parsed) | not read, ignored on purpose | neither game reads it |

## PR #1707: stock Armada II rules on for the Fleet Operations profiles

Evidence grade for every row: read from the executable and the hook, static.
Before: the rule was off in the profile. After: the stock Armada II rule runs.
`Fo3` is the 3.x line, `Fo4` is the Roots engine.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `weapon_hit_roll` | Fo3, FleetOps4 | off | stock rule | the engine leaves the routine unchanged |
| `weapon_target_damage` | Fo3, FleetOps4, Fo4 | off | stock rule (Roots' extra multiplier not implemented yet) | routine unchanged |
| `weapon_target_masks` | Fo3, FleetOps4, Fo4 | off | stock rule (the hook's extra target gate not implemented yet) | routine unchanged |
| `dying_phase` | Fo3, FleetOps4 | off | stock rule | routine unchanged; Fo4 stays off because Roots changes the death timer |
| `beam_damage_at_end` | Fo3, FleetOps4, Fo4 | off | stock rule, for the regular beam class (FO's own beam class not implemented yet) | routine unchanged |
| `ordnance_flight` | Fo3, FleetOps4, Fo4 | off | stock rule, for the stock torpedo classes (FO's own torpedo class not implemented yet) | routine unchanged |
| `warp_shape` | Fo3, FleetOps4, Fo4 | off | stock rule | routine unchanged |
| `warp_gates` | Fo3 | off | stock rule (FleetOps4, Fo4 unchanged) | routine unchanged |
| `warp_routing` | Fo3, FleetOps4, Fo4 | off | stock rule; zero dewarp multipliers in their own content find no fields | routine unchanged |
| `shield_zero_hold` | Fo3, FleetOps4, Fo4 | off | stock rule | routine unchanged |
| `engines_off_drift` | Fo3, FleetOps4, Fo4 | off | stock rule | routine unchanged |
| profile-name gates inside the stock routines | hero dying phase and its digest entry: Fo3, FleetOps4 (was Sta1Classic, Sta2Classic); 3D beam break distance and stock torpedo flight (default life, 3D launch and flight, drop of a target that turns hidden): Fo3, FleetOps4, Fo4 (was Sta1Classic, Sta2Classic); beam cancel by hiding nebula or planet: Fo3, FleetOps4, Fo4 (was Sta2Classic) | stock profiles only | every profile whose engine keeps the stock routine | the gates were narrower than the engines' difference |

Still off, not implemented yet: `weapon_hit_roll` and `dying_phase` in Fo4,
`weapon_cloak_fire` in all three, `pd_energy` in Fo3. `crew_weapon_delay` stays off everywhere (not measured).
