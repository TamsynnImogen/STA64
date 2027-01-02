# PR #2967: Special-weapon buttons and weapon pictures follow the originals

Evidence grade for every row: read from the executables and the hooks, static ("family": Armada II, Fleet Operations 3.x
and 4, Roots; "FO": the last three). Armada I and Native keep what they had unless a row names them.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Picture of a special weapon's button | family | `b_` and the weapon file's name, then the file name alone; point defence and most cloaks always showed text | `b_` and the weapon file's name, for every kind; text only where the content brings no such picture | the button routine builds this one name |
| When the button is enabled and can be pressed | family | point defence and specials shared with Armada I were locked while recharging or short of energy; cloaks, replacement and resource weapons never were | any kind is enabled while one selected craft has its technology and is no copy that may not use it; an aimed special shared with Armada I still has to be ready, as before, until `fix-order-recharging-specials.md` (Fleet Operations 4 and Roots draw its button enabled with the recharge fill, as before) | the button asks nothing else |
| When the button is lit | Armada II | a craft that could not fire now did not count | every craft the press reaches counts, so all of them must have it on | the light and the press ask the same craft |
| Light of a weapon with `isToggledOn` | FO | dark while every carrier recharged | lit | as above |
| Cloak button over several ships | family | each ship toggled its own cloak; never lit | none cloaked: all cloak; some or all: those uncloak; with Shift the others cloak; lit like any switch | the press is one on or off for all |
| Evolve menu button with several evolving classes selected | family, stock HUD | not drawn | drawn greyed | the button is shown by the first craft's flag, enabled for one class |
| Orders menu button | family | also for planets and mine fields with `ship` or `facility` | not for those two | the opener's two craft tests |
| Build button with a requirement marked `buttonHideUnavailable` | Fleet Operations 4, Roots | hidden only when the whole entry was unavailable | hidden while that requirement is unmet, whatever the other logic groups say | the same test as for special buttons |
| Recharge fill of a special's button | Fleet Operations 4, Roots | none for a replacement weapon; `cannonimp` against `shotDelay` | a replacement weapon fills by its `shotDelay`; `cannonimp` by the delay its last shot set | the hooks read the weapon's own wait |
| Weapon picture of a special the tech tree gives no button | FO | grey | no picture and no tooltip | the hooks leave it out |
| Weapon picture of a replacement weapon | FO | always ready | shows its reload | the common weapon wait |
| Weapon pictures while the pointer is on a special's button | FO | unchanged | the bright colour of the craft's other pictures is halved | the hooks single the weapon out |
| Weapons with an effect-bar icon after a change of class | FO | those of the class at the time of selection | those of the present class | the bar reads the craft's present weapons |
| `colorBorderNormal`, `colorBorderMouseOver`, `colorBorderDisabled` left out of the shared button ODF | Armada I, family | no border in that state | the engine's grey for that state | the engines set these before they read the file |
| Name in the commander choice of a weapon without `tooltip` | FO | the file name | `wpnName`, then the file name | ours: the ship's card does the same |
