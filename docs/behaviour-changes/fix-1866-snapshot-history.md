# PR #1873: Snapshots restore weapon target histories in every profile that keeps them

Evidence grade: not measured against an original; this is STA64's own snapshot codec agreeing with its own sim.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| restoring a snapshot that holds area-weapon target history rows | Fo4 (Roots), Fo3 | the restore refused the snapshot with `corrupt snapshot: CannonImp target history out of order`, although the sim writes those rows in those profiles; the replay digest matched | the rows restore; the snapshot gives the same digest as the recording | the reader accepted the rows only under the FleetOps4 profile, the sim keeps them wherever the weapon has the target rule |
