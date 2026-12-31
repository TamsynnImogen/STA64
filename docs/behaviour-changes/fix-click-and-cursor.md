# PR #0: The ringed ship is the one you click, and the cursor shows what the click does

Evidence grade for every row: read from the executables, static (Armada II, Fleet Operations 3.x and 4, Roots; "family"
below). Armada I and Native keep what they had unless a row names them.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| What a click, an order, an armed command and the cursor are aimed at | family | the nearest object on the ray through the pointer, which could be another one than the ringed object | the hovered object, the one with the ring | the engines ask one hover pick for all of them |
| Hover box of a nebula or a latinum field | family | grew with speed like a ship's | half its box, at any speed | the engine's fixed factor for these objects |
| Move of craft whose engines are all dead | family | the order was given; move cursor | no order, refused-move cursor, the computer's cannot-do line; one craft that can fly takes the order for all | no craft gives the move a valid vote |
| Right-click of colony ships on a planet none can take | family | a plain move | no order, refused-colonize cursor | the colony ship's own action is refused, not replaced |
| Alt held on a move, plain or armed | Fleet Operations, Roots (armed: Armada II too) | a plain move | a warp move with the warp cursor | the same routine as the Armada II right-click |
| Cursor over a gate that leads nowhere, or of craft that cannot enter it | family (Roots had the second half) | the gate cursor | the plain move cursor | the gate's entry check |
| Armed Move over a sensor array with `isTranswarpGate` and an open gate | family | a move to the place under the pointer | into the gate, with its cursor | the array offers the gate's action there too |
| Guard on an enemy's craft or station | family | refused | taken | neither the pointer nor the order asks whose the object is |
| Attack on a latinum field by craft whose regular weapon has `targetLocation` | Roots | an attack on the field | no attack by click; the armed command attacks the place | the engine's exception for that pair |
| Special-weapon hotkey over a disguised unit | family | asked its real owner | asks the side it shows | the engine asks the shown owner |
| Armed special weapon's cursor | family | the attack cursors | its own pair | the action table |
| Refused armed Rally and Decommission; an action with no cursor art | family (missing art: Armada II already) | the refused-move cursor; the pointer | the select cursor | the action table's first row |
| Tech assimilation aimed at a unit that may not be decommissioned | family | offered by the cursor, refused by the game | refused by the cursor too | one test |
| Armed command when the selection changes | family | stayed while the new selection could take it | dropped | a new selection sets the ordinary pointer again |
| Damaged-ship key | Roots | also took a craft that a yard was taking apart | passes it over | the engine no longer draws it |
