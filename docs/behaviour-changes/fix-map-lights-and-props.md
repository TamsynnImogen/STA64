# PR #3091: Map lights shine in the colour the map gives them

Evidence grade for every row: read from the executable, static (Armada II; the Fleet Operations builds and Roots run
the same routines unchanged), and read from data. Measured in Armada II: a ship between a white and a strongly coloured
light, and a planet there, look as they do here after the change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Colour of a map light in a binary map (`lightColorRed`, `lightColorGreen`, `lightColorBlue`) | A2, FO3, FO4, Roots | White. | The stored colour, as it is. | The light's class loads the colour from the map and lights the scene with it; the ODF has none. |
| Number of map lights | A2, FO3, FO4, Roots | The first two (Stock look: hulls and planets). | All of them. | Each light object of the map is registered as a light in every frame. |
| A map with one light | A2, FO3, FO4, Roots | Surfaces drawn by the general materials, and the Remaster look, got a second, weak white light. | The map's light alone. | No other light exists in the originals. |
| `EnableLight` in a mission | A2, FO3, FO4, Roots | Refused by the simulation: no effect. | Switches the labelled light off or on, as in Armada I. | The call sets the flag the lighting reads. |
| Saving a binary map in the editor | A2, FO3, FO4, Roots | Lost the colours of its lights. | Keeps them. | STA64's own writer. |
| Light on a planet (Stock look) | A2, FO3, FO4, Roots | The lights at full weight on black: a dark band between two lights. | Half of white always, three quarters of each light, plus the map's ambient colour, cut at full. | The lighting material the engine gives every planet layer. |
