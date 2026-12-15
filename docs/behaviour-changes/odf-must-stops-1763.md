# PR #2075: Keys the original engines ignore are ignored in those profiles (must-stops)

Evidence grade: read from the executable, static (the Fleet Operations hooks too for `curHealth`).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `curHealth` | Native | Read as the unit's starting hull | Read in no profile; the hull starts at `maxHealth` | No game reads it from an ODF, it is a save-file label (#1763; executables and hooks, static) |
| `affectedSystem` (micro-organism) | Armada II family | Values other than 0 and 1 drained crew, shields or other systems | Any value other than 0 drains special energy | The original takes the parent class's choice for other values (#1763; executable, static; dormant) |
| `duration` (borg bore) | Armada II family | Flight time when the ordnance has no `lifeSpan` | Ignored; flight stays zero without `lifeSpan` | No game reads it for the borg bore (#1763; executable, static; dormant) |
| `targetRange` (stock beams) | Armada II family | Reach limit of the shield disruptor, clairvoyant, psionic, accelerator, colony and resource beams | Taken only by the tech assimilation beam among the stock beams (tractor unchanged); the others end at their weapon range | Those classes never read the key (#1763; executable, static). Not dormant: some stock beams set the key, so their break range can change |
| `addToPathPlanner` | Armada I | 0 kept a nebula out of planning | Every nebula is planned | Armada I has no such key (#1763; executable, static; dormant) |
| `craft_max_speed_fraction` | Armada I | Applied the nebula speed fraction | Ignored | Armada I has no such key (#1763; executable, static; dormant) |
| `maxCrewGain` | Armada I | Station and producer-planet crew gain | Ignored (none) | Armada I has no such key (#1763; executable, static; dormant) |
| `recyclesInPlace` | Armada I | Craft recycled where it stands | Ignored | Armada I has no such key (#1763; executable, static; dormant) |
| `reserveItem#` | Armada I | Reserved a research slot for its build item | No slot is reserved | Armada I has no such key (#1763; executable, static; dormant) |
| `secondaryBuildItem#` | Armada I | Further research pod slots | Ignored | Armada I has no such key (#1763; executable, static; dormant) |
