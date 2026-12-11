# PR #1712: menu openers use the engine's fixed icon and tooltip table

Fixes a regression from #1710. Evidence grade for every row: read from the executable, static (stock Armada II,
Roots engine and hook, both Fleet Operations hook builds: the same in every Armada II family profile).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| formations opener icon | Fo4, Fo3, FleetOps4 (install menu `formations`) | since #1710 a text button, because sprite names were guessed from the menu key | the fixed formations opener sprite, as the shared opener | the engine fixes the opener's sprite name per menu type in code |
| formations opener tooltip | Armada II family | a tooltip key that exists in no install | the engine's formations tooltip key | the engine's table |
| opener sprite names | Armada II family | names guessed from the install's menu key | one fixed name per menu type (orders, build, research, evolve, trade, formations, ai) | the engine's table; the art itself stays config |
| opener with a missing sprite | Armada II family, stock HUD | a text label | an empty cell, still clickable, with its tooltip | the engine draws nothing for a missing sprite and has no opener label |
