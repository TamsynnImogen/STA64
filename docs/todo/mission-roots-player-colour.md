# Roots player colour from the map (part of #2028)

- [ ] Non-mission games still start without seat colour state, so `player.color` reads white there until a script writes one; the original applies each lobby seat's colour outside missions. Seed it once the lobby colour is in the shared match setup (today it is a local choice, `with_local_colour`). (#2028)
- [ ] The client (`viewer::TeamColours`) and content (`sta_content::TeamPalette`) each read `teamcolor.odf`; let the client draw from the content table so the two cannot differ. (#2028)
- [?] A map colour entry past the colour table, or a name the file does not set, writes no seat colour (the seat keeps its palette colour, `player.color` reads white); what the original reads there is not established. (#2028)
- [?] A mission seat now draws in its map colour from the first tick (simulation state), where it drew its seat's palette entry before; matches the original's mission rule (read from the executable, static), not compared on the bench. (#2028)
