# PR #2759: A special's button press is an order to every craft that has the weapon

Evidence grade: read from the executable, static; the Fleet Operations hooks change none of it but the cease-fire checks. Not measured in a running game. Armada I and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Special without a target, a craft that attacks | Sta2Classic, Fo3, FleetOps4, Fo4 | The craft kept its ordered target when the special was not ready; when it fired, a new attack order without a target replaced whatever the craft did | The craft forgets the ordered target, ready or not, and its attack goes on without one | The press is a command, and every command clears the ordered target first |
| Special without a target, a craft that moves | Sta2Classic, Fo3, FleetOps4, Fo4 | A special that fired gave an attack order without a target, which ended the move | The move goes on | `switchToAttack` and `needTarget` follow only a special ordered at a target |
| Fusion of a separated craft's halves, `switchToAttack` on or absent | Sta2Classic, Fo3, FleetOps4, Fo4 | The special ended in an attack without a target, so the halves never met | The halves fuse | As the second row |
| Special without a target and without `warpEnable`, a craft at warp | Sta2Classic, Fo3, FleetOps4, Fo4 | The craft stopped | It drops out of warp and flies on at impulse speed | The press cancels the wish to warp, not the move |
| Cloak pressed during an attack | Sta2Classic, Fo3, FleetOps4, Fo4 | The craft cloaked and soon decloaked to attack; with `switchToAttack` off it stopped | It stays cloaked, the attack goes on without its target | An attack asks a craft to decloak only for an ordered target |
| Press that switches a special off (or, with Shift, on) for some of the selected craft | Sta2Classic, Fo3, FleetOps4, Fo4 | The other craft took no order | Their weapon stays as it is, but the press counts for them too: ordered target, waiting special order and warp as above | The command goes to every craft that may use the weapon |
| Special order still waiting for its target, then a special without a target | Sta2Classic, Fo3, FleetOps4, Fo4 | The craft flew on to where the old target was | The waiting order ends; the craft attacks without a target | As the first row |
| Special at a target out of reach, a craft that cannot move or a station | Sta2Classic, Fo3, FleetOps4, Fo4 | Refused | Kept until the target comes into reach; a station goes on building | The original stores the order whatever the reach |
| Cease-fire, a waiting or new special at a target whose weapon does not set `overrideCeaseFire` | Fo3, FleetOps4, Fo4 | A waiting order was kept; a new one was ignored and the button locked | The craft stops; the button is not locked | The attack routine turns the order into a stop |
| Computer player's special without a target | Sta2Classic, Fo3, FleetOps4, Fo4 | The craft got an attack order without a target or, at warp, a stop | It goes on with what it was doing | A computer player fires its specials directly, without a command |
