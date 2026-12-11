# PR #1724: cloaking core follows each game's rule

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
