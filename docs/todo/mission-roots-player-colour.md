# Roots player colour from the map (part of #2028)

- [x] Games without a mission have no seat colour state for `player.color`. (accepted: no script runs outside a mission, so nothing reads it; a lobby colour is each player's own choice and must not reach a script)
- [x] The client (`viewer::TeamColours`) and content (`sta_content::TeamPalette`) each read `teamcolor.odf`; let the client draw from the content table so the two cannot differ. (done: the client reads content's file reader and name tables)
