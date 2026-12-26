# PR #2859: A ship behind a row of stations gets out again

- [ ] A ship behind a row of stations flies over them only once the stuck-order watch has counted 10 seconds without progress. The watch does not count for a builder on its way to a building site, for a ship that is ordered again within that time or for one whose target moves every tick (an attacker, a freighter on its circle): they stay behind the row.
- [ ] A ship that hangs exactly in the mouth of a gap narrower than itself, between the map's edge and a row of stations, can still stay there (Armada II family): `Grid::open_entry` finds a cell for it that it does not get to. Asking for a free cell of its own instead gets it out, but then a ship ordered to a point inside a station climbs over that station.
