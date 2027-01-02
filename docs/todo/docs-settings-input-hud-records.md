# Records for settings, input map and HUD layouts

- [ ] [A2 FO3 FO4 Roots] The construction bar on the card of one ship or station is placed from `infoSingleConstructionBarArea`, which no game of this line reads; they read `infoSingleConstructionArea`. In Armada II the two differ, so the bar stands in the wrong place.
- [ ] [FO3 FO4 Roots] The colours `SelectionRectangleColor` and `groupTextColor` of the layout are not used.
- [ ] [A1] Information card: the subsystem icons (`infoSystem`) and the officer line are not drawn; the cinematic window has no small form and no button frames.
- [ ] [A1 A2 FO3 FO4 Roots] The communications menu is not built from the layout; Armada II's button is greyed.
- [ ] [A1 A2 FO3 FO4 Roots] Camera, zoom, scroll, selection, group and menu controls come from STA64's own keys, several of them fixed, not from the input map. Armada I's order words are not read either.
- [ ] [A2 FO3 FO4 Roots] Controls without any key in STA64: select all, next ship by kind, focus on the next selected, hide the HUD, reset the view, screen picture, quick save.
- [ ] [A1 A2 FO3 FO4 Roots] `minimapFogSprite`, `minimapShroudSprite` and `<panel>DefaultCursor` are not read: a mod that names another picture or pointer is not followed.
- [ ] [A1 A2 FO3 FO4 Roots] The box about a player who stopped answering and the box for a player who still loads are not built.
- [ ] [A2 FO3 FO4 Roots] The popup command palette and the second palette place are not built; in the Fleet Operations line the place of the palette on the narrow screen layouts was not compared.
- [ ] [A2 FO3 FO4 Roots] No replay control bar on the HUD; no build box (`buildBox*`, Fleet Operations line).
- [ ] [A1 A2 FO3 FO4 Roots] Settings graded no and likely visible: scroll speeds and accelerations, what a detail level draws, the fade of distant craft, the stardate, the text and button colours of the Fleet Operations line.
- [ ] [?] [A1] `BUTTON_LOCATION_RESEARCH_UPGRADE`, `BUTTON_LOCATION_UPGRADE` and `BUTTON_LOCATION_TRANSPORT_SPECIAL` are read but place no button yet.
- [ ] [?] Some mouse words of the input map (the middle and right button, the double holds) had no traced reader in the Armada II family; they are graded no, not ignored.
