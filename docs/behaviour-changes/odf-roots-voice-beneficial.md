# PR #2178: Roots keys: no alarm voices for beneficial hits, toggle-off acknowledges

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Hit alerts for a beneficial weapon (`beneficial`) | Fo3, FleetOps4, Fo4 | A heal or other beneficial hit by another player's unit played the enemy-engaged or base-under-attack line | Plays neither (executable and hooks, static) | The Fleet Operations hit hooks skip the alert for a beneficial weapon; stock Armada II keeps it and is unchanged |
| Special order that switches a toggle weapon off (`eventAcknowledge`, `attackSpeech`) | Sta2Classic, Fo3, FleetOps4, Fo4 | Said the attack line when `attackSpeech` is on | Says `eventAcknowledge` (the order's activate flag is clear); applies to the point-defence toggle only, the one toggle with state the voice can see | Executable, static |
