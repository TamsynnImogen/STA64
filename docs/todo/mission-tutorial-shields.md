# Script shield writes on helper objects

## Follow-ups

- [x] Script `SetMaxShields` / `maxShields` reaches hidden helper objects and planets: the sim now uses the same target gate as the shield fraction. The stock max setter has the same gate as the fraction setter (craft bit set, removed flag clear; writes both pools; read from the executable, static).
- [?] Script shield writes on a prop that is not of the engine's craft class (a wormhole): the sim now accepts them; whether the original refuses them can only be settled on the bench. STA64 follows the best static reading (the setter belongs to the craft class).
- [x] Script shield writes on a ship or station with no hull left: accepted, as in the original, which has no hull check and refuses only a flagged-removed object (read from the executable, static).
