# Roots player colour from the map (part of #2028)

- [ ] Non-mission games still start without seat colour state, so `player.color` reads white there until a script writes one; the original applies each lobby seat's colour outside missions. Seed it once the lobby colour is in the shared match setup (today it is a local choice, `with_local_colour`).
- [ ] The client (`viewer::TeamColours`) and content (`sta_content::TeamPalette`) each read `teamcolor.odf`; let the client draw from the content table so the two cannot differ.
