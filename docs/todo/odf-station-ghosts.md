# Fog: stations leave lit last-seen copies (PR #PRNUM)

## Needs your check

- [?] [A2 FO Roots A1] A station that leaves sight stays as a dark still copy with its team colour darkened, and goes when a ship sees its spot again; compare with the original on the bench (#1772), including a station destroyed while out of sight.
- [?] [A2 FO Roots] Copy opacity: the copies' pass sets a half intensity that, read statically, only sprite drawing uses, so STA64 draws the copy's meshes opaque; confirm on the bench (#1772) that a fogged station hides what is behind it.
- [?] [A2 FO Roots A1] The texture's self-lit texels (and A2FOExtensions emissive maps) still glow on a copy, and the highlight keeps the part's own exponent (the ghost material's is not read); compare a station with lit windows out of sight on the bench (#1772).

## Follow-ups

- [ ] [all] Saved games do not keep the station copies (client memory): after loading, copies form again only as stations leave sight. The original saves them; keep them with the explored memory in the save's client part.
- [ ] [all] Minimap: the original draws a blip for every last-seen copy; STA64's minimap shows none for station copies yet.
- [ ] [all] Copies of other objects created or destroyed during the match (moons, wrecks, other non-craft objects) are not kept yet; only stations, planets, nebulae and asteroid fields have out-of-sight copies.
- [ ] [all] A station copy loses its damage decals and turret aim when it is made (those systems follow the live unit); a copy of a station under construction keeps the reveal it had.
- [ ] [A1] The copies' pass in Armada I is read from its strings and its key reader only; the drawing routine is not traced, so STA64 draws Armada I copies as the Armada II family does without the team factor.
