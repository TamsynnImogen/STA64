# Orders a replacement hands on (`replacementMaintainOrders`)

- [x] [FO4 Roots] Whether an earlier move shifts the goal of a formation ship that is replaced on the way. (measured in Roots: it does not; the new ship flies to the plain point of the last order; STA64 does the same since PR #2663)
- [ ] [FO3] `replacementMaintainOrders`: colonize, transport attack, trade and build orders are handed on with their target in the 3.x hook, and a ship behind the leader of a formation move goes on holding station; STA64 hands on the flight they started with, or nothing, and the flight to the leader's goal (#2300).
