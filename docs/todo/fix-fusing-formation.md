# Fusing formation

- [?] A fusing weapon in a running game: whether a stop ordered to a ship on its way holds the fusion up until the time runs out, the height at which the fused ship of a cube appears, how the turn and the closing in look, and whether an enemy of the same race hears `eventCancel`.
- [ ] A fusing weapon's `fireSound` loops on every ship from the moment they close in until the fused ship is there (Armada II family; read from the executable, static). STA64 plays it once per ship.
- [?] Fleet Operations and Roots: whether the hooks hand the ranks or the experience of the ships on to the fused ship. The engine itself has neither.
- [?] Whether the leader of a gathering, which has no move of its own, answers an attacker in the original. STA64 keeps every ship of a fusion out of the idle answer to an attack, which would call the fusion off.
- [ ] Crew of fused ships is added up and capped by the fused class, but given back by share on separating: a mod whose fused class holds less crew than its parts together gains crew by repeating the two. Small rule difference, no stock pairing known.
- [ ] A called-off fusion returns the metal, not the special energy and recharge it took at the start. Whether the original returns them was not read.
- [ ] A fusing weapon whose `multiReq` rows add up to 256 ships or more in one group overflows the count of places. Limit the group or refuse the rows when the files are read.
- [ ] When the ordered ships carry different fusing weapons in the same slot, the ship with the lowest number decides which one is used.
