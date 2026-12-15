# PR #2086: Crew casualties of blasts and crew-status reloads follow each game

Evidence grade for every row: read from the executables and hooks, static (not measured).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shockwave blast crew law (`damageThreshold`, `shieldCrewModifier`, `hullCrewModifier` of the shockwave ODF) | A1, A2, FO 3.x, FO 4, Roots | a blast frame used the crew rule of the weapon that started it, or none (latinum freighter, mine array); artillery blasts drew the shell's variance a second time | each frame goes through shields, a location roll and the crew laws with the shockwave's own keys; its variance is drawn once | the blast routine looks up the shockwave's own crew keys and allocates each frame like a weapon hit |
| reload at yellow or red crew status (`weaponYellow`, `weaponRed`, `crewYellowStatus`, `crewRedStatus`, `crewAffectsWeaponDelay`) | A1, A2, FO 3.x, FO 4, Roots | reloads ignored the crew status | a reload takes the race's yellow or red factor at or below the race's thresholds, unless the weapon sets `crewAffectsWeaponDelay = 0` | the shot timer routine of every engine multiplies the delay by this factor |
