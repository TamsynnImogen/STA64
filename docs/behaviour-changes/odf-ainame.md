# PR #2402: aiName chooses the behaviour controller

Evidence grade: read from the executable, static (stock Armada II, the Roots engine byte-identical in these routines; the Fleet Operations engines run the stock routines; Armada I's list from its executable; the fighter controller from the Fleet Operations hooks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `aiName` missing, empty or unknown on a craft or station | A1, A2, FO 3.x, FO 4, Roots | the unit took every order | the unit takes no unit order, from the player, a computer player or a mission script; the others in the same order still take it; gifts and build orders unchanged | no controller is attached, and only the controller carries out orders |
| `aiName` written in another case | A1, A2, FO 3.x, FO 4, Roots | the trader and scavenger roles matched any case | the name must match exactly, else no controller (and no role) | the controller lookup is case sensitive |
| `aiName` naming a controller the game lacks | A1 (all but the craft, starbase and salvage controllers); A2 (fighter controller) | ignored, the unit took orders | no controller: no orders | each game registers only its own controllers |
