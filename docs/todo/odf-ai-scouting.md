# Computer scouts roam and take refuge in nebulae (Armada II family)

## Follow-ups

- [ ] The roaming draw is made on every STA64 tick (thirty a second); the length of the engines' craft step was not established.
- [x] The refuge nebula's position is the region's drawn centre, standing in for the nebula object's position, which was not read. (read since, #2523: the engines take the nebula's placed origin, which is the drawn centre STA64 uses)
- [x] The engines' refuge search lets a later `nebulaType` 4 nebula whose centre lies within one unit of the scout replace the first one, and takes the first only inside the search's starting bound (its value was not read); STA64 always takes the first live one. (done in #2523: `orders/a2_scout.rs` `refuge_nebula` takes the first live one unless a later one lies strictly within one unit, the last such)
