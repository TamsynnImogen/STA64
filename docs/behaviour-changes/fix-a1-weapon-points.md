# PR #3028: Armada I: fire from the weapon's node nearest the target

Evidence grade for every row: read from the executable, static. Not yet confirmed in the running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `weaponHardpoints#`, where a shot leaves | A1 | the unit's centre for the rules, the slot's first node for what is drawn | the listed node nearest the target among those within `range` of it, chosen for each shot; rules and picture agree | the engine chooses a node for each shot |
| reach of a weapon | A1 | from the unit's centre | from each node to the target's centre, in space | the engine asks the nodes, not the unit |
| no usable node (no list, only unknown names, none in reach) | A1 | fired from the centre | an ordinary weapon is silent and does not reload; the ship keeps its target | the engine launches nothing |
| where an attacker stops | A1 | at a distance from centre and radii | closes in further while no node reaches, never nearer than the usual goal beside the target | STA64's own, so that it does not stand silent (`docs/DIFFERENCES.md`) |
| return fire | A1 | at an attacker within range of the unit's centre | also at one that a node reaches | STA64's own, as attackers now hit from farther out |
| `areacannon`, `areamissile` | A1 | hit every target around the unit | goes off and reloads, skips each target no node reaches | the node is chosen for each target |
| `pointdefenselaser` | A1 | shot at missiles from the centre | shoots only at a missile a node reaches; uses energy either way | the same choice, at a point |
| special aimed at a unit or a point | A1 | used when the unit's centre reached | used, and paid, only when a node reaches; a mission's order that no node can ever carry out ends | the engine refuses it |
| special without a target (a mine layer) | A1 | left from the centre | leaves from the node nearest a point just behind the centre; without one it is not used | the engine aims it there |
| `toggleweapon` without a node | A1 | made its object at the centre | switches on and is paid, makes no object | only the launch fails |
| artillery, the node it is drawn from | A1, A2, FO | not told to the picture | the node the round starts at | the picture could show another node |
| fire arc at a point | A1 | tested | not tested | the engine tests the arc only for a unit |
| `buildHardpoint` absent | A1 | the yard's centre | the default node, else 1.5 radii ahead of the yard | the producer's set-up |
| `buildHardpoint` empty or not in the model | A1 | the yard's centre | 1.5 radii ahead of the yard | the same |
| `repairHardpoint` not in the model | A1 | beside the yard | 1.5 radii ahead, the waiting line behind that | the same |
