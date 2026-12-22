# Fog: stations leave lit last-seen copies (PR #2483)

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
- [ ] [all] Review: two sight masks (#2484). The sim decides what a side sees by a point-in-range test per sensor, the client's fog grid by cells rescanned on its own beat; the original decides both with one mask. Interim, in this PR: a copy goes when its cell is in sight on a grid rescan made after the copy was made, so a copy made where the two disagree for good goes on the next rescan instead of staying for ever (`render/station_copies.rs`, `StationMemory::step`). Still open: decide the copy's spot with the sim's own sight, or make the grid the sim's mask.
- [x] [all] Review: the station memory was reset only when the local player changed. It now belongs to one game (`SimLink::game`, new for every link, loaded save and editor checkpoint) and `map::clear_match` resets it; tested with two matches in a row and a reused id.
- [x] [all] Review: a station that left sight and was destroyed between two drawn updates left no copy. The copy is now made from its last in-sight spot whenever it leaves the side's view, unless the sim no longer has it and its cell is in sight now (destroyed in sight).
- [ ] [all] Review: the replay claim ("a replay seen through the same seat makes the same copies") holds only up to the grid's own beat and the drawn frames; copies are client state and may differ by a frame or two between runs.
- [ ] [tool] Review: install-content performance runs with `Fog=1` (the `fleet-*` scenes) now keep the first seat as the local player every frame; before, the map view reset it to none, so their earlier numbers were taken without the seat's fog and are not comparable with new ones.
