# PR #2854: A mission script's special weapon order closes in on its target

Evidence grade: read from the executables, static (the script call is the same in Armada II and Roots, and gives the same command as a player's order). Armada I and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Special_Attack` of a mission script at a target out of reach | A2, FO 3.x, FO 4, Roots | nothing happened: the order was dropped | the craft closes in and fires on arrival, whoever owns it (the weapon must take the target, as before); its earlier orders are replaced | the script call gives the same command as a player's special order |
| the same while the weapon recharges, lacks energy or ammunition, or the weapons are off | A2, FO 3.x, FO 4, Roots | the order was dropped | as for a player: spent without a shot when in reach, held while the weapons are off | the same command |
| the same during a cease-fire | A2, FO 3.x, FO 4, Roots | the craft went on with what it did | the craft stops | the same command |
| a later special order of the script while the craft closes in | A2, FO 3.x, FO 4, Roots | (nothing was held) | replaces the first and ends its course, also without a target or at one the weapon does not take | a new command replaces the old one |
| a held special order of a computer player's craft that cannot move (engines off, a station) | A2, FO 3.x, FO 4, Roots | the order ended at once | the craft waits until the target comes into reach | the command does not record who gave it |
| what a script reads on the way | A2, FO 3.x, FO 4, Roots | the craft's other order | `GetCurrentCommand` 7, `OutOfSpecialAttackMode` false until the order is spent | the craft carries out the special attack |

Not changed: what the script call returns (nothing), what a script's special order without a target fires, and orders in reach with a ready weapon. Stock Armada II missions order special weapons by script (read from data), so they reach this rule wherever the target is out of reach at that moment; no mission was played for this.
