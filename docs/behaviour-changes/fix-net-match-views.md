# PR #2986: a network match shows the ships' system states

Evidence grade: not measured (no rule of the originals changes; the network match now shows what the local match shows).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| system states of a ship in a network match (HUD system readouts and icons, weapon button tint, wireframe tint, shields-down effect) | all | every system shown whole and switched on, whatever the simulation held; the shields-down effect also played for a generator that was only switched off | shown as in a local match: the share of hit points left and whether each system is on | the network match's world source did not pass the simulation's system rows on to the client |
