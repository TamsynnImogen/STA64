# PR #0: Aimed specials shared with Armada I take an order while they recharge

The aimed specials the Armada II family shares with Armada I: a repair team, a ship copier, a stasis weapon. "Family":
Armada II, Fleet Operations 3.x and 4, Roots. Evidence grade: read from the executables and the hooks, static (their order
path asks no weapon class, so these follow the rule of every other aimed special); `regularWeaponDelay` is read
from Armada I's own executable too (static) and measured there. In Armada I and Native only the row that names them changes.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Order while recharging or short of energy | family | no order: the button was greyed (Fleet Operations 4 and Roots: enabled with the recharge fill, but without effect) | the button is enabled and the order replaces the ship's orders: the ship closes in, fires if the weapon is ready in reach, else the order is used up without a shot | the order path asks no readiness |
| Order at a target out of reach | family | refused | the ship closes in and fires | the same path |
| Order with the weapons off | family | refused | kept until they are back; another order, a stop or the loss of the target ends it | the trigger refuses and is tried again |
| Reach at a unit | family | centre to centre on the map plane | the reach of every other weapon, with both ships' radii, in three dimensions | the weapon classes share one reach test |
| `switchToAttack`, `needTarget`, `warpEnable` after the shot | family | none; the ship kept its orders | as after any special ordered at a target | the follow-up asks no weapon class |
| Research at the shot of a mission script's order, or of an order given earlier | family | not kept, so not asked | not asked | the order path asks it when the order is given |
| `regularWeaponDelay` of the specials shared with Armada I, point defence aside | Armada I, family, Native | not applied | the regular weapons wait after it fires | the rule holds for every special |
