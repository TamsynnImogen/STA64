# PR #2868: The shield generator is off while something keeps the shields down

Evidence grade: read from the executables and the Fleet Operations and Roots hooks, static. The causes are a nebula with
`disableShields`, a stock cloak, a Fleet Operations cloak with `disableShield` and each pulse of a crew transfer.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| The shield generator while a cause holds it, and up to a second after | Sta2Classic, Fo3, FleetOps4, Fo4 | counted as on | off: in the panel, the icons, the glow and vents of the model, and for scripts (`ShieldGeneratorActive`, `ShieldGeneratorDisabled`) | the cause runs the generator's disable timer |
| The same, a damaged generator after that time | Sta2Classic, Fo3, FleetOps4, Fo4 | counted as on | off until it is whole, no longer "disabled" | a system comes back with full hit points |
| The same | Native | counted as on | off, as in Armada II | STA64's choice: Native has these shield rules too |
| Hit location: a generator at zero hit points while a cause holds it | Sta2Classic, Fo3, FleetOps4, Fo4 | could be hit | is not hit | a system that is off at zero has no weight |
| A ship's own repair of its generator while a cause holds it | Sta2Classic, Fo3, FleetOps4, Fo4 | went on, so a damaged generator, and with it the shields, came back sooner | waits for the timer: nothing in a nebula or under a stock cloak, one step per pulse of a transfer; goes on under a Fleet Operations cloak | the repair looks at the timer after its count, before the causes set it again |
| Sparks of a system that is off only until it is whole, such as a destroyed one half repaired | all | none | sparks, as while it was at zero | its repair runs; the sparks are the repair's |
| `<System>Disabled` for a system that a script disabled for good and that is also destroyed, or still on | Sta2Classic, Fo3, FleetOps4, Fo4 | false | true, and its icon, while the system is off, is yellow | the question reads the flag |
| A ship at a yard, or a repair ship's target, whose only damage is on a system a script disabled for good | Sta2Classic, Fo3, FleetOps4, Fo4 | stayed for a repair that never comes | is done | such a system does not count as in need of repair |
| Repair by a yard, a repair ship or a nebula of a system whose disable timer runs, whatever set it (also a weapon's timed effect) | Sta2Classic, Fo3, FleetOps4, Fo4 | mended it | does not, a Fleet Operations cloak included | they have the same test, outside the craft's own update |
