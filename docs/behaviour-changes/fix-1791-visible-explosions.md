# PR #2383: Audio: retain sight of visible enemy explosions at removal

Evidence grade: read from data, original playback not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Local audibility of destruction and its shockwave | All | The visible set excluded removed opponents | Use the unit's position and sight immediately before the tick that removed it | Keep visible blasts spatial while suppressing hidden contacts and stale sightings. |
