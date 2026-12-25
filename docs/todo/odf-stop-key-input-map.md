# The stop key from the install's input map

## Needs your check

- [?] Roots: with ships and a yard that is building selected, press the key the install's input map gives stop. The ships should stop with one acknowledgement and the yard should cancel one build; Space should do nothing. Then rebind Stop under Controls: the new key stops and the map's key no longer does. The Controls page and the stop button's tooltip should show the key in use.

## Follow-ups

- [ ] The conflict check on the Controls page still counts S and Space as stop keys for Armada I and STA64's own content, because the settings are shared across installs. Giving Space to another action binds Stop to the map's key as shown; where that key is a chord, a mouse button or taken in another game, Stop has to be rebound by hand first.
- [ ] The other order actions show STA64's own default key on the Controls page, not the one the input map gives them; only Stop shows the key in use.
- [ ] A stop key that needs a modifier or is a mouse button is not written into the stop button's tooltip, which has room for one character; the text keeps its own letter.
- [ ] A rebound stop key (and STA64's own keys, where the map gives none) goes to every own selected unit, yards alone included, and drops a producer's whole queue, as STA64's stop always did. Decide whether it should follow the map key's rules.
- [ ] The other palette commands still go only to the selected units that have the command's source flags (`action_feed`). In the original one unit with the flags is enough and every own selected craft gets the command (executable, static), each refusing what it cannot do. Not changed here: STA64 offers a command only when every recipient can take it, so mixed selections would lose commands until that rule changes too.
- [ ] In the original a command press also closes an open palette menu, as the cancel does (executable, static); STA64 leaves it open for the other commands.
- [ ] A producer whose current build a stop ends gets the cancel only, not the stop itself, so an armed yard or starbase that is building keeps firing and keeps its other tasks. In the original it loses the build and stops as well (executable, static). An order that ends one build and the unit's other activity is needed.
