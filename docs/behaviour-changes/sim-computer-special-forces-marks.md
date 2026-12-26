# PR #2840: A computer player marks its special forces as the originals do (Armada II family)

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A computer player's craft in an all-out attack that sees no enemy | Sta2Classic, Fo3, FleetOps4, Fo4 | Out of the planner, but not special forces: they retreated to repair once they had a target, and still counted in the build totals | Special forces until their owner changes: they never retreat (`retreatStrength`, `crewRetreatRatio`, `crewRedStatus`) and leave the build totals, so the computer builds replacements. A drawn scout or strike-force craft among them stays in the totals. The next all-out attack takes them again | Read from the executables, static |
| A computer player's strike-force craft | Sta2Classic, Fo3, FleetOps4, Fo4 | They retreated to repair | Special forces: they never retreat, still count in the build totals, and still fight in their strike force | Read from the executables, static |
| A computer player's scouts drawn to scout | Sta2Classic, Fo3, FleetOps4, Fo4 | Only kept out of the planner | Special forces too; they still count in the build totals | Read from the executables, static |
| A special-forces craft in a strike force | Sta2Classic, Fo3, FleetOps4, Fo4 | It left the strike force | It stays and follows the force's orders. It still leaves any other fleet | The strike force's steps do not ask for the mark (read from the executable, static) |
| Automatic special weapons of special-forces craft, the computer's and those a mission script marks | Sta2Classic, Fo3, FleetOps4, Fo4 | Never | While the craft attacks; not while it moves, follows, guards, searches and destroys or stands idle | The attack routine does not ask for the mark, the others do (read from the executable, static) |
| Armada I, Native | Sta1Classic, Native | The computer marks nothing | Unchanged | Armada I's computer player not compared; Native ours |
