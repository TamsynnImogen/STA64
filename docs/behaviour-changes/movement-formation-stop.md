# PR #2677: An order to a whole formation reaches every ship

Evidence grade: an error in STA64, not a rule read from the originals. Synthetic regression tests.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| an order given to all ships of a formation move at once, such as a stop, patrol or attack | every profile | ships that took over the lead while the others left the group got the old destination again and could fly on to it | every ship carries out the new order | the ships of one order now leave their group together |
| a stop for part of a formation, the leader among them | every profile | a stopped ship could be handed the old destination again | the stopped ships stay, the others fly on under a new leader | as above |
