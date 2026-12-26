# PR #2823: Small faults from the playtest of 1.0.3-alpha

Evidence for the originals' side: read from the executables of Armada I and Armada II, static; not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A tab or other code below the space in any text drawn with a mod's sprite font | All | Skipped by the stock HUD's text only; drawn as "?" everywhere else, for example in the tooltips of Fleet Operations and Roots. | Skipped everywhere, with no glyph and no width. | As the originals. |
| Separators in the match settings on the briefing card, the Admiral's Log (screen and text export) and the map editor's buttons | All | Separated by a middle dot, which Fleet Operations' and Roots' fonts draw as a picture of a word. | Separated by a dash. | STA64's own card. |
| Dates in the lists of saved games | All | UTC. | The time zone of the player's system. | STA64's own text. |
| Refusal of a save another version or build of STA64 made | All | The technical reason, with format numbers or the build's fingerprint. | One plain sentence; the numbers are in the log. | STA64's own text. |
| A caption of the install that ends in a full stop, before a reason on the save screens | All | Followed by ": " and the reason. | The reason starts a new sentence. | STA64's own text. |
| Ships of the scene behind the menus that the game or mod does not have | All | Another large ship or station of the race in its place, or a grey box where that one had no model. | Left out. | STA64's own scene; the originals have none. |
| The planet of that scene when the game or mod lacks its textures | All | A plain pale ball. | Left out; the stars remain. | STA64's own scene; the originals have none. |
| A unit of the match behind the loading screen, under the pointer | All | Its tooltip showed over the loading screen. | No unit is hovered until the match is on screen. | STA64's own loading order. |
