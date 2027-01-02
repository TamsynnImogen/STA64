# PR #3051: Only shipyards and starbases use the builder info panel

Evidence grade: read from the executable and the hooks, static; also measured with the Roots rules for the objects that keep the single places (planet, research station, trading station, construction ship). The yards' builder places are read, not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Choice between the builder places (`infoBuild...`) and the single places (`infoSingle...`, `infoSystem...`) of the info panel, and the panel height | Fo3, FleetOps4, Fo4, and mods with the Fleet Operations HUD | Any finished object with a build list or a running queue had the builder places: planets with `buildItem`, research stations, module yards, evolving ships. | Only objects of class `shipyard` and `starbase`, whoever owns them and whether or not they build. Armada II had this rule already. | The original asks for the class only, and never for a planet. |
| Production queue of an object without the builder places | as above | In the panel's queue slots. | The same where the slots fit the single panel; else in STA64's own card beside the panel, as for Armada II. | Follows from the row above. |
