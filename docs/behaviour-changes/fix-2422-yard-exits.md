# PR #2427: Resume free flight along the shipyard repair exit axis

The separation between guided departure and rally steering follows the original queue rule. Carrying velocity into normal flight is a native implementation.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Repair departure | Profiles with a guided repair exit and independent velocity control | The first free step reused velocity and control state from the approach | Free flight starts with the speed and heading at the output plane | The approach could pull a ship sideways even with a clear, straight rally |
