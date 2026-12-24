# Names a map file gives its craft

- [ ] [A2 FO3 FO4 Roots] A map also stores, for each craft and station, which entry of its class's `possibleCraftNames` it has; a craft with neither an entry nor a name has no name at all. The original takes both over as it loads the map (read from the executable, static). STA64 lets such a craft draw a name. Needs `sta_bzn` to read the entry number.
- [ ] [A2 FO3 FO4 Roots] A name is cut at STA64's limit for names (64 bytes); the original's map field holds 127.
- [?] Load a mission whose map names some ships: each shows its map name on the selection card, also after saving and loading. After a mission renames one, the new name shows.
