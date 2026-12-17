# Script shield writes on helper objects

## Follow-ups

- [ ] Script `SetMaxShields` / `maxShields` on hidden helper objects and planets of the engine's craft class: the sim still accepts the edit on live ships and stations only, while the loader's `maxShields` setter writes any craft-class object (read from the executable, static).
- [?] Script shield writes on a prop that is not of the engine's craft class (a wormhole): the sim now accepts them; whether the original refuses them can only be settled on the bench. STA64 follows the best static reading (the setter belongs to the craft class).
- [?] Script shield writes on a ship or station with no hull left or dying: the original's loader setter has no hull check and the stock call refuses only on one object flag (read from the executable, static; STA64 keeps the refusal for a unit with no hull).
