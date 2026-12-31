# PR #0: Building, recycling and debris look as in the original

Evidence grade for every row unless it says otherwise: read from the executables, static (the replacement keys: from
the Fleet Operations hooks). "Armada II family": Armada II, Fleet Operations 3 and 4, Roots. All of it is drawing only.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A unit being recycled | all | drawn whole until it vanished | its model loses its faces, with sparks, until none is left | the original draws the build backwards (Armada I: not read, it follows the others) |
| A cancelled build | Armada II family, Native | vanished at once | comes apart from where it stood, over `DECONSTRUCT_PERCENT_TIME` of the build time | as above |
| A yard that dies while it builds, a rig that dies at its site (`fix-packages-together.md`), an unfinished station that is destroyed | Armada II family, Native | the ship or site vanished; the station left the pieces of a whole one | the faces that stood fly apart | the original breaks up the revealed faces |
| An unfinished station that is destroyed | Armada I | left the pieces of a whole one | leaves none | not read; the pieces of a whole model were wrong for an unfinished one |
| A unit destroyed while it is recycled | all | could throw the pieces of its whole hull | the faces that stood fly apart, once, when it is gone (Armada I: nothing) | the original breaks up the effect and throws no hull pieces |
| An evolver's cocoon | Armada II family, Native | stood at its model's size and vanished | fades in, grows from the evolver's size to the product's and breaks into pieces | read from the original |
| Sprites and emitters of a model under construction | all | hidden until the end | show with the first face; those of the running lights at the end | read from the original |
| A yard without `buildAnimation` | Armada I (shipyards), Armada II family (shipyards and starbases) | played its model's tracks when a build started and ended | keeps still | only the key moves the model |
| `replacementAnimate` | Fleet Operations 3 and 4, Roots | not read | the new unit's model plays its animation once | read from the hooks |
| `replacementFractionSOD` | Fleet Operations 3 and 4, Roots | not read | the named model breaks into pieces where the old unit was | read from the hooks |
| A gemini copy whose time is up | Armada I | vanished | comes apart over about three seconds (measured) | measured |
| Builds of units a cineractive reveals | all | not drawn | drawn | STA64's own fault |
